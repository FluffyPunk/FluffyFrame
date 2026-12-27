//! The arbitration run being played, from EE.log, and the record kept once it
//! ends (no original: WFHelper's run analysis wasn't ported). What's counted
//! and how follows arbi.guide's analyzer (<https://arbi.guide/analyzer/>): the
//! mission's real start and extraction, the breaks between rounds, the enemies
//! (with what never ticks left out), each rotation's reward, how crowded the map
//! was, and the Vitus Essence such a run gives.
//!
//! Drones and enemies are AI, so only the host logs them: solo and hosted runs
//! show them, a client sees the run start, its rotations and end but no AI.

use std::collections::HashMap;
use std::time::Instant;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::ee_log_monitor::LogEvent;

/// What an arbitration's log line tells, while one is being played.
#[derive(Debug, Clone, PartialEq)]
pub enum ArbiStep {
    /// The host's AI created an agent.
    Spawn(Spawn),
    /// The game removed a drone that saw no player for 20 s.
    DroneDespawned,
    /// A rotation's reward was given; `pause` when the fight stops for it
    /// (Defense and Interception's reward screen, Disruption's round end).
    Rotation { pause: bool },
    /// Fighting (again): a wave or round started. `begins` marks the mission's
    /// own start (Defense's first wave, Interception's first capture, Survival
    /// and Void Cascade going endless, Disruption's first round).
    Fighting { begins: bool },
    /// The fight stopped between waves or rounds.
    Paused,
    /// Every player is extracting: the run's end.
    Extracted,
}

/// The drone's agent type.
const DRONE_AGENT: &str = "CorpusEliteShieldDroneAgent";
const AGENT_CREATED: &str = "OnAgentCreated /Npc/";
/// `Arbitration.lua: Destroying CorpusEliteShieldDroneAvatar38 for not seeing a player for 20sec, …`
const DRONE_DESPAWNED: &str = "Arbitration.lua: Destroying ";
const EXTRACTING: &str = "ExtractionTimer.lua: EOM: All players extracting";
/// Rewards that stop the fight: Defense, Mirror Defense and Interception show
/// the reward screen; Disruption's round end reaches clients too, then the
/// host logs the reward (one rotation: they're 30 s apart at most).
const PAUSING_REWARDS: [&str; 3] = [
    "Created /Lotus/Interface/DefenseReward.swf",
    "Disruption: State change: ARTIFACT_ROUND_DONE",
    "Disruption: Endless mission reward given",
];
/// Survival and Void Cascade give theirs every five minutes without stopping.
const REWARDS: [&str; 2] = ["SurvivalMission.lua: Survival: Gave reward tier", "ZarimanSurvivalMission.lua: Gave reward tier"];
const BEGINS: [&str; 2] = ["SurvivalMission.lua: Survival: Starting survival", "Zariman Survival (Void Cascade): State Change: ENDLESS"];
const DISRUPTION_ROUND: &str = "Disruption: State change: ARTIFACT_ROUND";
const WAVE_STARTS: [&str; 2] = ["WaveDefend.lua: Starting wave", "LoopDefend.lua: Loop Defense wave:"];
const DEFENSE_WAVE: &str = "WaveDefend.lua: Defense wave: ";
const BETWEEN_WAVES: &str = "WaveDefend.lua: _SleepBetweenWaves";
const INTERCEPTION: &str = "TerritoryMission.lua";
/// Infested Salvage: state 3 ends a round, 2 starts the next.
const SALVAGE_STATE: &str = "PurifyMission.lua: ModeState = ";

/// Reads an arbitration's log line.
pub fn step(line: &str) -> Option<ArbiStep> {
    if let Some((_, agent)) = line.split_once(AGENT_CREATED) {
        return Some(ArbiStep::Spawn(Spawn::parse(agent)?));
    }
    if line.contains(DRONE_DESPAWNED) {
        return Some(ArbiStep::DroneDespawned);
    }
    if line.contains(EXTRACTING) {
        return Some(ArbiStep::Extracted);
    }
    if PAUSING_REWARDS.iter().any(|r| line.contains(r)) {
        return Some(ArbiStep::Rotation { pause: true });
    }
    if REWARDS.iter().any(|r| line.contains(r)) {
        return Some(ArbiStep::Rotation { pause: false });
    }
    if BEGINS.iter().any(|r| line.contains(r)) || line.contains(DISRUPTION_ROUND) {
        return Some(ArbiStep::Fighting { begins: true });
    }
    if let Some((_, wave)) = line.split_once(DEFENSE_WAVE) {
        return Some(ArbiStep::Fighting { begins: wave.trim() == "1" });
    }
    if WAVE_STARTS.iter().any(|r| line.contains(r)) {
        return Some(ArbiStep::Fighting { begins: false });
    }
    if line.contains(INTERCEPTION) {
        let lower = line.to_ascii_lowercase();
        return Some(ArbiStep::Fighting { begins: lower.contains("control") || lower.contains("captured") });
    }
    if line.contains(BETWEEN_WAVES) {
        return Some(ArbiStep::Paused);
    }
    match line.split_once(SALVAGE_STATE)?.1.split_whitespace().next()? {
        "3" => Some(ArbiStep::Paused),
        "2" => Some(ArbiStep::Fighting { begins: false }),
        _ => None,
    }
}

/// Agents that are never the mission's enemies (the squad's, allies', props),
/// matched in the lowercased line, as arbi.guide leaves them out.
const NOT_ENEMIES: [&str; 11] = [
    "replicant",
    "rjcrew",
    "petavatar",
    "voidclone",
    "turret",
    "dropship",
    "catbrowpetagent",
    "allyagent",
    "summonmotorcycle",
    "summon motorcycle",
    "autoturretagentshipremaster",
];

/// An agent the host's AI created in an arbitration, from the rest of its line
/// (`CorpusEliteShieldDroneAgent14 Live 9 Spawned 2 Ticking 5 … MonitoredTicking 4 …`).
#[derive(Debug, Clone, PartialEq)]
pub struct Spawn {
    /// Its type, the instance number cut (`CorpusEliteShieldDroneAgent`).
    pub agent: String,
    /// The AI's monitored ticking count as it spawned (about how many enemies
    /// are up), when the line has it.
    pub ticking: Option<u32>,
    /// Spawned but not ticking (`Spawned 3 Ignored Ticking 0`): not counted.
    pub ignored: bool,
    /// Not the squad's companion, an ally or a turret.
    pub enemy: bool,
}

impl Spawn {
    pub fn parse(rest: &str) -> Option<Self> {
        let words: Vec<&str> = rest.split_whitespace().collect();
        let agent = words.first()?.trim_end_matches(|c: char| c.is_ascii_digit());
        let drone = agent == DRONE_AGENT;
        let lower = rest.to_ascii_lowercase();
        let enemy = drone || !(NOT_ENEMIES.iter().any(|n| lower.contains(n)) || is_companion(agent));
        let ticking = words.windows(2).find(|w| w[0] == "MonitoredTicking").and_then(|w| w[1].parse().ok());
        let ignored = !drone
            && words.windows(4).any(|w| w[0] == "Spawned" && w[1].parse::<u32>().is_ok() && w[2] == "Ignored" && w[3] == "Ticking");
        Some(Self { agent: agent.to_string(), ticking, ignored, enemy })
    }

    pub fn is_drone(&self) -> bool {
        self.agent == DRONE_AGENT
    }
}

/// A player's pet, sentinel or other companion.
fn is_companion(agent: &str) -> bool {
    let a = agent.to_ascii_lowercase();
    a.ends_with("petagent")
        || a == "sentinelagent"
        || (a.ends_with("agent") && ["predasite", "vulpaphyla", "helminthcharger", "companion"].iter().any(|p| a.starts_with(p)))
}

/// Enemy counts kept for the saturation histogram: one bucket per count up to
/// this, then one for more.
const MAX_EXACT_COUNT: usize = 50;
/// Spawn lines further apart than this don't tell the count in between.
const MAX_SAMPLE_GAP: f64 = 29.0;

#[derive(Debug, Clone)]
pub struct ArbiRun {
    /// The node's id (`ClanNode21`).
    pub node: String,
    /// The game's name for it (`Kelashin (Neptune) - Arbitration`).
    pub name: Option<String>,
    /// The level's tileset folder (`InfestedCorpusShipSurvival`).
    pub tileset: Option<String>,
    /// Log time the run's level connected; run times count from here.
    pub started: f64,
    /// When the mission itself started (seconds into the run).
    pub mission_start: Option<f64>,
    /// When each drone spawned (seconds into the run).
    pub drones: Vec<f64>,
    /// Drones the game removed for not seeing a player for 20 s: they drop
    /// no Vitus, so spawned minus these is roughly what could be killed.
    pub despawned: u32,
    /// When each rotation's reward was given (seconds into the run).
    pub rotations: Vec<f64>,
    /// Breaks between waves or rounds (seconds into the run), and one open.
    pub pauses: Vec<(f64, f64)>,
    pause: Option<f64>,
    /// When every player started extracting (seconds into the run).
    pub extracted: Option<f64>,
    /// The latest enemy count the AI logged.
    pub on_field: Option<u32>,
    /// Spawns by agent type, to tell the enemies from what never ticks.
    agents: HashMap<String, AgentTally>,
    /// The previous enemy's type and the AI's ticking count, judged by the next one's.
    last_spawn: Option<(String, Option<u32>)>,
    /// The last enemy count sample, and seconds spent at each count.
    last_sample: Option<(f64, u32)>,
    live_seconds: Vec<f64>,
    /// When the run ended (seconds into it).
    pub ended: Option<f64>,
    /// It ended on its own rather than aborted (or cut off by the game closing).
    pub completed: bool,
    /// The newest log time seen and when it arrived, to tell the run's time
    /// between log lines.
    seen: (f64, Instant),
}

#[derive(Debug, Clone, Default)]
struct AgentTally {
    /// Counted spawns (not the ignored ones) by the rotation they came in.
    per_rotation: Vec<u32>,
    /// The ticking count rose after one of this type spawned.
    ticked: bool,
    /// It didn't after one did.
    stalled: bool,
}

impl AgentTally {
    /// Agents of a type that never once raised the count (props, objectives)
    /// aren't enemies, as arbi.guide filters them. Drones always are.
    fn counts(&self, agent: &str) -> bool {
        agent == DRONE_AGENT || self.ticked || !self.stalled
    }
}

impl ArbiRun {
    pub fn new(node: String, name: Option<String>, tileset: Option<String>, at: f64) -> Self {
        Self {
            node,
            name,
            tileset,
            started: at,
            mission_start: None,
            drones: Vec::new(),
            despawned: 0,
            rotations: Vec::new(),
            pauses: Vec::new(),
            pause: None,
            extracted: None,
            on_field: None,
            agents: HashMap::new(),
            last_spawn: None,
            last_sample: None,
            live_seconds: vec![0.0; MAX_EXACT_COUNT + 2],
            ended: None,
            completed: false,
            seen: (at, Instant::now()),
        }
    }

    /// Applies an EE.log event; returns whether it changed the run.
    pub fn apply(&mut self, ev: &LogEvent) -> bool {
        if self.ended.is_some() {
            return false;
        }
        match ev {
            LogEvent::Arbi(at, step) => {
                if !self.step(at - self.started, step) {
                    return false;
                }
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
        if let Some(end) = self.ended {
            self.resume(end);
        }
        true
    }

    fn step(&mut self, t: f64, step: &ArbiStep) -> bool {
        if self.extracted.is_some() {
            return false;
        }
        match step {
            ArbiStep::Spawn(spawn) => {
                if let Some(count) = spawn.ticking {
                    self.sample(t, count);
                }
                if !spawn.enemy {
                    return false;
                }
                if spawn.is_drone() {
                    self.drones.push(t);
                }
                self.spawned(spawn);
            }
            ArbiStep::DroneDespawned => self.despawned += 1,
            ArbiStep::Rotation { pause } => {
                // Some modes log a reward twice (Disruption's round end, then
                // the host's reward): one rotation can't follow another this soon.
                if self.rotations.last().is_some_and(|last| t - last <= 30.0) {
                    return false;
                }
                self.rotations.push(t);
                if *pause {
                    self.pause.get_or_insert(t);
                }
            }
            ArbiStep::Fighting { begins } => {
                if *begins && self.mission_start.is_none() && self.rotations.is_empty() {
                    self.mission_start = Some(t);
                }
                self.resume(t);
            }
            ArbiStep::Paused => {
                self.pause.get_or_insert(t);
            }
            ArbiStep::Extracted => {
                self.extracted = Some(t);
                self.resume(t);
            }
        }
        true
    }

    fn resume(&mut self, t: f64) {
        if let Some(from) = self.pause.take()
            && t > from
        {
            self.pauses.push((from, t));
        }
    }

    /// The enemy count held from the last sample until this one: time at it,
    /// unless the gap is too long to tell or the fight was stopped.
    fn sample(&mut self, t: f64, count: u32) {
        self.on_field = Some(count);
        if let Some((from, held)) = self.last_sample.replace((t, count))
            && let Some(start) = self.mission_start
        {
            let from = from.max(start);
            let paused = self.pause.is_some() || self.pauses.last().is_some_and(|&(_, end)| end > from);
            if t > from && t - from <= MAX_SAMPLE_GAP && !paused {
                self.live_seconds[(held as usize).min(MAX_EXACT_COUNT + 1)] += t - from;
            }
        }
    }

    /// Counts an enemy. The AI's ticking count rising by the next spawn tells
    /// the previous agent is live.
    fn spawned(&mut self, spawn: &Spawn) {
        if let Some((prev, Some(prev_ticks))) = self.last_spawn.take()
            && let Some(ticks) = spawn.ticking
            && let Some(tally) = self.agents.get_mut(&prev)
        {
            if ticks > prev_ticks {
                tally.ticked = true;
            } else {
                tally.stalled = true;
            }
        }
        let rotation = self.rotations.len();
        let tally = self.agents.entry(spawn.agent.clone()).or_default();
        if !spawn.ignored {
            if tally.per_rotation.len() <= rotation {
                tally.per_rotation.resize(rotation + 1, 0);
            }
            tally.per_rotation[rotation] += 1;
        }
        self.last_spawn = Some((spawn.agent.clone(), spawn.ticking));
    }

    fn counted(&self) -> impl Iterator<Item = (&String, &AgentTally)> {
        self.agents.iter().filter(|(agent, t)| t.counts(agent))
    }

    /// Enemies spawned so far, drones included (arbi.guide's count).
    pub fn enemies(&self) -> u32 {
        self.counted().map(|(_, t)| t.per_rotation.iter().sum::<u32>()).sum()
    }

    fn saw(&mut self, at: f64) {
        if at >= self.seen.0 {
            self.seen = (at, Instant::now());
        }
    }

    /// Ends the run at the last line seen: a new one started without the
    /// log showing this one's end.
    pub fn cut_short(&mut self) {
        let end = *self.ended.get_or_insert(self.seen.0 - self.started);
        self.resume(end);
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

    /// The fight's seconds up to `at` (seconds into the run), breaks between
    /// waves or rounds left out, as [`ArbiRecord::active_secs`] counts them.
    pub fn active_secs(&self, at: f64) -> f64 {
        let start = self.mission_start.unwrap_or(0.0);
        let end = self.extracted.map_or(at, |x| x.min(at));
        let open = self.pause.map(|p| (p, end));
        let paused: f64 = self.pauses.iter().copied().chain(open).map(|(a, b)| (b.min(end) - a.max(start)).max(0.0)).sum();
        (end - start - paused).max(0.0)
    }

    /// The Vitus an hour the run is on pace for at `at` (seconds into it):
    /// what [`Vitus::expected`] gives for its drones and rotations so far over
    /// elapsed time since level connection, including waiting and breaks.
    /// `None` before one elapsed minute, or without drones.
    pub fn vitus_per_hour(&self, at: f64) -> Option<f64> {
        let secs = self.extracted.map_or(at, |x| x.min(at)).max(0.0);
        let mirror_defense = is_mirror_defense(&self.node);
        (secs >= 60.0 && !self.drones.is_empty())
            .then(|| Vitus::expected(&self.drones, self.rotations.len(), mirror_defense, dark_sector_bonus(self.name.as_deref())).mean * 3600.0 / secs)
    }

    /// The count that makes a crowded map for `mission_type` and the share of
    /// the fight so far at it or above, as [`ArbiRecord::saturation`] reports
    /// it. `None` before the AI's counts cover a minute.
    pub fn crowded(&self, mission_type: &str) -> Option<(u32, f64)> {
        let (_, threshold) = saturation_scale(mission_type, &self.node);
        let total: f64 = self.live_seconds.iter().sum();
        let above: f64 = self.live_seconds.iter().skip(threshold as usize).sum();
        (total >= 60.0).then_some((threshold, above / total))
    }

    /// Nothing happened in it: aborted while loading, before the mission
    /// started (a few enemies may have spawned with the level).
    pub fn is_empty(&self) -> bool {
        self.mission_start.is_none() && self.rotations.is_empty() && self.drones.is_empty()
    }

    /// The run as kept once it ended.
    pub fn record(&self, ended_at: DateTime<Utc>) -> ArbiRecord {
        let mut composition: Vec<(String, u32)> =
            self.counted().map(|(agent, t)| (agent.clone(), t.per_rotation.iter().sum())).filter(|(_, n)| *n > 0).collect();
        composition.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let enemies_per_rotation = (0..self.rotations.len())
            .map(|r| self.counted().map(|(_, t)| t.per_rotation.get(r).copied().unwrap_or(0)).sum())
            .collect();
        ArbiRecord {
            ended_at,
            node: self.node.clone(),
            name: self.name.clone(),
            duration: self.elapsed(),
            drones: self.drones.clone(),
            despawned: self.despawned,
            completed: self.completed,
            enemies: Some(self.enemies()),
            rotations: self.rotations.clone(),
            tileset: self.tileset.clone(),
            mission_start: self.mission_start,
            extracted: self.extracted,
            pauses: self.pauses.clone(),
            composition,
            enemies_per_rotation,
            live_seconds: self.live_seconds.clone(),
            actual_vitus: None,
        }
    }
}

/// A finished arbitration, as saved for the run analyzer. Fields added later
/// read as empty from older runs.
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
    /// Enemies spawned, drones included; `None` for runs saved before they
    /// were counted.
    #[serde(default)]
    pub enemies: Option<u32>,
    /// When each rotation's reward was given (seconds into the run).
    #[serde(default)]
    pub rotations: Vec<f64>,
    /// The level's tileset folder (`InfestedCorpusShipSurvival`).
    #[serde(default)]
    pub tileset: Option<String>,
    /// When the mission itself started (seconds into the run).
    #[serde(default)]
    pub mission_start: Option<f64>,
    /// When every player started extracting (seconds into the run).
    #[serde(default)]
    pub extracted: Option<f64>,
    /// Breaks between waves or rounds (seconds into the run).
    #[serde(default)]
    pub pauses: Vec<(f64, f64)>,
    /// Enemies by agent type, most first.
    #[serde(default)]
    pub composition: Vec<(String, u32)>,
    /// Enemies spawned in each rotation, up to its reward.
    #[serde(default)]
    pub enemies_per_rotation: Vec<u32>,
    /// Seconds spent at each enemy count (the last bucket: more than 50).
    #[serde(default)]
    pub live_seconds: Vec<f64>,
    /// The Vitus Essence the player says the run gave.
    #[serde(default)]
    pub actual_vitus: Option<u32>,
}

fn completed_by_default() -> bool {
    true
}

impl ArbiRecord {
    /// When the fight started (seconds into the run): the mission's own start
    /// when the log tells it, else the level loading.
    pub fn fight_start(&self) -> f64 {
        self.mission_start.unwrap_or(0.0)
    }

    /// Extraction, else the run's end.
    pub fn fight_end(&self) -> f64 {
        self.extracted.unwrap_or(self.duration)
    }

    /// From the mission's start to extraction.
    pub fn total_secs(&self) -> f64 {
        (self.fight_end() - self.fight_start()).max(0.0)
    }

    /// Seconds paused between `from` and `to`.
    fn paused(&self, from: f64, to: f64) -> f64 {
        self.pauses.iter().map(|&(a, b)| (b.min(to) - a.max(from)).max(0.0)).sum()
    }

    /// The fight's time, breaks between waves or rounds left out: what rates count.
    pub fn active_secs(&self) -> f64 {
        (self.total_secs() - self.paused(self.fight_start(), self.fight_end())).max(0.0)
    }

    pub fn mean_interval(&self) -> Option<f64> {
        mean_gap(&self.drones)
    }

    pub fn drones_per_hour(&self) -> Option<f64> {
        let secs = self.active_secs();
        (secs >= 60.0).then_some(self.drones.len() as f64 * 3600.0 / secs)
    }

    pub fn enemies_per_minute(&self) -> Option<f64> {
        let secs = self.active_secs();
        let enemies = self.enemies?;
        (secs >= 60.0).then_some(enemies as f64 * 60.0 / secs)
    }

    /// Other enemies for each drone (arbi.guide's: drones aren't counted twice).
    pub fn enemies_per_drone(&self) -> Option<f64> {
        let drones = self.drones.len() as f64;
        let enemies = self.enemies?;
        (drones > 0.0).then(|| (enemies as f64 - drones).max(0.0) / drones)
    }

    /// Each rotation: from the last reward (the fight's start for the first)
    /// to its own, and its fighting seconds.
    pub fn rotation_phases(&self) -> Vec<(f64, f64, f64)> {
        let mut from = self.fight_start();
        self.rotations
            .iter()
            .map(|&to| {
                let phase = (from, to, (to - from - self.paused(from, to)).max(0.0));
                from = to;
                phase
            })
            .collect()
    }

    /// Drones spawned in each rotation, up to its reward.
    pub fn drones_per_rotation(&self) -> Vec<usize> {
        let mut from = f64::NEG_INFINITY;
        self.rotations
            .iter()
            .map(|&to| {
                let n = self.drones.iter().filter(|&&d| d > from && d <= to).count();
                from = to;
                n
            })
            .collect()
    }

    /// How long the squad waited for each next drone.
    pub fn cadence(&self) -> Cadence {
        let (start, end) = (self.fight_start(), self.fight_end());
        let drones: Vec<f64> = self.drones.iter().copied().filter(|&d| d >= start && d <= end).collect();
        let gaps: Vec<f64> = drones.windows(2).map(|w| w[1] - w[0] - self.paused(w[0], w[1])).filter(|&g| g > 0.0).collect();
        let total: f64 = gaps.iter().sum();
        let mut shares = [0.0; CADENCE_EDGES.len() + 1];
        for g in &gaps {
            shares[CADENCE_EDGES.iter().position(|e| g < e).unwrap_or(CADENCE_EDGES.len())] += g;
        }
        let dry: f64 = gaps.iter().filter(|&&g| g >= 12.0).sum();
        if total > 0.0 {
            shares.iter_mut().for_each(|s| *s /= total);
        }
        let peak = (0..drones.len()).map(|i| drones[i..].iter().take_while(|&&e| e - drones[i] < 10.0).count()).max().unwrap_or(0);
        Cadence { shares, dry: if total > 0.0 { dry / total } else { 0.0 }, peak_10s: peak }
    }

    /// Share of the fight at each enemy count, on `mission_type`'s scale.
    pub fn saturation(&self, mission_type: &str) -> Saturation {
        let (edges, threshold) = saturation_scale(mission_type, &self.node);
        let total: f64 = self.live_seconds.iter().sum();
        let share = |secs: f64| if total > 0.0 { secs / total } else { 0.0 };
        let mut rows = Vec::new();
        let mut lower = 0;
        for &edge in edges.iter().chain([&u32::MAX]) {
            let secs: f64 = self.live_seconds.iter().enumerate().filter(|&(n, _)| (lower..edge).contains(&(n as u32))).map(|(_, s)| s).sum();
            let label = if edge == u32::MAX { format!("{lower}+") } else { format!("{lower}-{}", edge - 1) };
            rows.push((label, share(secs)));
            lower = edge;
        }
        let above: f64 = self.live_seconds.iter().skip(threshold as usize).sum();
        let active = self.active_secs();
        Saturation {
            rows,
            threshold,
            above: share(above),
            coverage: if active > 0.0 { (total / active).min(1.0) } else { 0.0 },
            known: total > 0.0,
        }
    }

    fn is_mirror_defense(&self) -> bool {
        is_mirror_defense(&self.node)
    }

    /// The node's Dark Sector Resource Drop Chance bonus (0 elsewhere).
    pub fn drop_bonus(&self) -> f64 {
        dark_sector_bonus(self.name.as_deref())
    }

    /// The Vitus Essence the run should have given; `None` without drones (a
    /// client's run) or for runs saved before rotations were kept.
    pub fn vitus(&self) -> Option<Vitus> {
        (self.enemies.is_some() && !self.drones.is_empty())
            .then(|| Vitus::expected(&self.drones, self.rotations.len(), self.is_mirror_defense(), self.drop_bonus()))
    }
}

/// Drone gaps below each edge (seconds), then the rest.
pub const CADENCE_EDGES: [f64; 6] = [1.0, 2.0, 3.0, 5.0, 8.0, 12.0];

/// How long the squad waited for drones.
#[derive(Debug, Clone, PartialEq)]
pub struct Cadence {
    /// Share of the waiting spent in gaps of each [`CADENCE_EDGES`] bucket.
    pub shares: [f64; CADENCE_EDGES.len() + 1],
    /// Share of it spent in gaps of 12 s or more.
    pub dry: f64,
    /// The most drones that spawned within 10 s.
    pub peak_10s: usize,
}

/// How crowded the map was.
#[derive(Debug, Clone, PartialEq)]
pub struct Saturation {
    /// Enemy count ranges and the share of the fight at each.
    pub rows: Vec<(String, f64)>,
    /// What counts as a crowded map for the mission type…
    pub threshold: u32,
    /// …and the share of the fight at it or above.
    pub above: f64,
    /// Share of the fight the AI's counts cover.
    pub coverage: f64,
    /// The run has counts at all (runs saved before they were kept don't).
    pub known: bool,
}

/// Nodes whose arbitration is Mirror Defense (Tyana Pass, Munio).
const MIRROR_DEFENSE_NODES: [&str; 2] = ["SolNode450", "SolNode719"];

/// Dark Sector nodes and their Resource Drop Chance bonus, from the wiki's
/// table (fixed since the Dark Sector conflicts ended). Node names are unique
/// across planets.
const DARK_SECTORS: [(&str, f64); 26] = [
    ("Coba", 0.15), ("Tikal", 0.15), ("Romula", 0.10), ("Malva", 0.10), ("Kadesh", 0.20), ("Wahiba", 0.20),
    ("Memphis", 0.25), ("Zeugma", 0.25), ("Seimeni", 0.35), ("Gabii", 0.35), ("Sinai", 0.20), ("Cameria", 0.20),
    ("Larzac", 0.25), ("Cholistan", 0.25), ("Assur", 0.25), ("Ur", 0.25), ("Caracol", 0.20), ("Piscinas", 0.20),
    ("Yursa", 0.30), ("Kelashin", 0.30), ("Hieracon", 0.35), ("Sechura", 0.35), ("Zabala", 0.30), ("Akkad", 0.30),
    ("Amarna", 0.25), ("Sangeru", 0.25),
];

/// The Dark Sector Resource Drop Chance bonus of a node, from the game's
/// name for it (`Kelashin (Neptune) - Arbitration`); 0 for other nodes.
pub fn dark_sector_bonus(name: Option<&str>) -> f64 {
    let node = name.and_then(|n| n.split(" (").next()).unwrap_or_default().trim();
    DARK_SECTORS.iter().find(|(n, _)| *n == node).map_or(0.0, |&(_, bonus)| bonus)
}

fn is_mirror_defense(node: &str) -> bool {
    MIRROR_DEFENSE_NODES.contains(&node)
}

/// The enemy-count ranges saturation is charted in for `mission_type`, and
/// the count that makes a crowded map, as arbi.guide scales them: modes that
/// keep the map full have higher ones.
fn saturation_scale(mission_type: &str, node: &str) -> (&'static [u32], u32) {
    let busy = ["Survival", "Disruption", "Void Cascade"].contains(&mission_type);
    let edges: &[u32] = if busy || is_mirror_defense(node) { &[5, 10, 15, 20, 25, 30, 33, 36, 40] } else { &[3, 6, 9, 12, 15, 18, 21, 24, 27] };
    (edges, if busy { 30 } else { 15 })
}

/// Expected Vitus Essence, arbi.guide's model: each rotation gives one and a
/// chance of a bonus three (two in Mirror Defense: 7 % for the first four
/// rotations, 10 % after); each drone drops a pickup at 12 % with a Resource
/// Drop Chance Booster, 15 % with a Resource blessing too (taken as fresh at
/// the start: it lasts 3 h), worth 2, or 4 for a Retriever proc (18 %).
/// Beyond arbi.guide, a Dark Sector node's Resource Drop Chance bonus
/// multiplies the drones' chance as the booster and blessing do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vitus {
    pub mean: f64,
    /// Standard deviation.
    pub spread: f64,
}

/// Luck levels, worst first: the share of runs that give at least as much,
/// and its z-score in the normal approximation.
pub const LUCK_LEVELS: [(f64, &str); 7] =
    [(-2.3263, "99%"), (-1.2816, "90%"), (-0.6745, "75%"), (0.0, "50%"), (0.6745, "25%"), (1.2816, "10%"), (2.3263, "1%")];

impl Vitus {
    /// `drop_bonus`: the node's extra Resource Drop Chance ([`dark_sector_bonus`]).
    pub fn expected(drones: &[f64], rotations: usize, mirror_defense: bool, drop_bonus: f64) -> Self {
        const BLESSING_SECS: f64 = 3.0 * 3600.0;
        let bonus = if mirror_defense { 2.0 } else { 3.0 };
        let (early, late) = (rotations.min(4) as f64, rotations.saturating_sub(4) as f64);
        let mut mean = rotations as f64 + bonus * (early * 0.07 + late * 0.10);
        let mut var = bonus * bonus * (early * 0.07 * 0.93 + late * 0.10 * 0.90);

        let blessed = drones.iter().filter(|&&d| d <= BLESSING_SECS).count() as f64;
        let boosted = drones.len() as f64 - blessed;
        let (with_blessing, boosted_only) = ((0.15 * (1.0 + drop_bonus)).min(1.0), (0.12 * (1.0 + drop_bonus)).min(1.0));
        let drops = blessed * with_blessing + boosted * boosted_only;
        let drops_var = blessed * with_blessing * (1.0 - with_blessing) + boosted * boosted_only * (1.0 - boosted_only);
        let (value, value_sq) = (4.0 * 0.18 + 2.0 * 0.82, 16.0 * 0.18 + 4.0 * 0.82);
        mean += drops * value;
        var += drops * (value_sq - value * value) + value * value * drops_var;
        Self { mean, spread: var.max(0.0).sqrt() }
    }

    /// The total at each of [`LUCK_LEVELS`].
    pub fn at(&self, level: usize) -> u32 {
        (self.mean + LUCK_LEVELS[level].0 * self.spread).round().max(0.0) as u32
    }

    /// Which of [`LUCK_LEVELS`] a run that gave `actual` reached: the best
    /// whose cutoff it meets, those around the middle split at the average's
    /// neighbours.
    pub fn luck(&self, actual: u32) -> usize {
        let v = actual as f64;
        let cut = |i: usize| self.mean + LUCK_LEVELS[i].0 * self.spread;
        if v >= cut(6) {
            6
        } else if v >= cut(5) {
            5
        } else if v >= cut(4) {
            4
        } else if v > cut(2) {
            3
        } else if v > cut(1) {
            2
        } else if v > cut(0) {
            1
        } else {
            0
        }
    }

    /// What 80 % of such runs give: the 10th to the 90th percentile.
    pub fn likely(&self) -> (u32, u32) {
        (self.at(1), self.at(5))
    }
}

/// Finds the Vitus Essence an arbitration gave from inventory reads: the count
/// before the run against the first read after it that shows a change. Reads
/// happen on their own after a mission ends; the game only pays out then, so
/// reads during the run keep the count before it current. The +1 every
/// completed rotation pays stays in, as [`Vitus::expected`] counts it too.
#[derive(Debug, Default)]
pub struct VitusWatch {
    /// The run in play (its `started`) and the count before it, if one was read.
    live: Option<(f64, Option<u64>)>,
    /// A saved run waiting for its payout: when it ended and the count before it.
    saved: Option<(DateTime<Utc>, u64)>,
}

impl VitusWatch {
    /// The live run changed; `vitus` is the inventory's count at the moment.
    pub fn run(&mut self, run: &ArbiRun, vitus: Option<u64>) {
        if self.live.is_none_or(|(started, _)| started != run.started) {
            self.live = Some((run.started, vitus));
        }
    }

    /// The live run was saved. Only an extracted run with a rotation pays
    /// out, and one already filled in is left as it is.
    pub fn saved(&mut self, record: &ArbiRecord) {
        let before = self.live.take().and_then(|(_, vitus)| vitus);
        self.saved = before
            .filter(|_| record.completed && !record.rotations.is_empty() && record.actual_vitus.is_none())
            .map(|before| (record.ended_at, before));
    }

    /// The inventory was read: the run it settles (by its `ended_at`) and the
    /// Vitus it gave. An unchanged count means the payout isn't in yet; a
    /// lower one means some was spent since, so nothing is said.
    pub fn inventory(&mut self, vitus: u64) -> Option<(DateTime<Utc>, u32)> {
        if let Some((_, before)) = &mut self.live {
            *before = Some(vitus);
        }
        let (ended_at, before) = self.saved?;
        if vitus == before {
            return None;
        }
        self.saved = None;
        let got = vitus.checked_sub(before)?;
        Some((ended_at, u32::try_from(got).ok()?))
    }
}

/// Average seconds between drone spawns.
fn mean_gap(drones: &[f64]) -> Option<f64> {
    let (first, last) = (drones.first()?, drones.last()?);
    (drones.len() > 1).then(|| (last - first) / (drones.len() - 1) as f64)
}

/// An agent type or tileset folder as words (`SlowBombBipedAgent` → `Slow Bomb Biped`).
pub fn words(name: &str) -> String {
    let base = name.strip_suffix("Agent").unwrap_or(name);
    let chars: Vec<char> = base.chars().collect();
    let mut out = String::with_capacity(base.len() + 4);
    for (i, &c) in chars.iter().enumerate() {
        let next_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
        if i > 0 && c.is_uppercase() && (chars[i - 1].is_lowercase() || next_lower) {
            out.push(' ');
        }
        out.push(if c == '_' { ' ' } else { c });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t: f64, step: ArbiStep) -> LogEvent {
        LogEvent::Arbi(t, step)
    }

    fn drone(t: f64) -> LogEvent {
        spawn(t, "CorpusEliteShieldDroneAgent1 Live 1")
    }

    fn spawn(t: f64, line: &str) -> LogEvent {
        at(t, ArbiStep::Spawn(Spawn::parse(line).unwrap()))
    }

    #[test]
    fn counts_drones_from_the_run_start_until_it_ends() {
        let mut run = ArbiRun::new("ClanNode21".into(), None, None, 398.0);
        for ev in [
            drone(413.0),
            drone(474.0),
            at(475.0, ArbiStep::DroneDespawned),
            drone(533.0),
            LogEvent::ArbitrationEnded { at: 1598.0, completed: true },
            drone(1600.0),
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
    fn takes_a_runs_vitus_from_the_inventory_reads_around_it() {
        let mut watch = VitusWatch::default();
        let mut run = ArbiRun::new("ClanNode21".into(), None, None, 398.0);
        watch.run(&run, Some(100));
        assert_eq!(watch.inventory(120), None, "a read during the run moves the count before it");
        run.apply(&LogEvent::Arbi(700.0, ArbiStep::Rotation { pause: false }));
        run.apply(&LogEvent::ArbitrationEnded { at: 800.0, completed: true });
        watch.run(&run, Some(120));
        let ended_at = Utc::now();
        let mut record = run.record(ended_at);
        record.rotations = vec![300.0];
        watch.saved(&record);
        assert_eq!(watch.inventory(120), None, "not paid out yet");
        assert_eq!(watch.inventory(127), Some((ended_at, 7)));
        assert_eq!(watch.inventory(140), None, "settled once");

        // Aborted, or nothing read before it: nothing to say.
        let mut other = ArbiRun::new("ClanNode21".into(), None, None, 900.0);
        watch.run(&other, None);
        other.apply(&LogEvent::ArbitrationEnded { at: 1000.0, completed: true });
        let mut record = other.record(ended_at);
        record.rotations = vec![300.0];
        watch.saved(&record);
        assert_eq!(watch.inventory(150), None);
    }

    #[test]
    fn paces_vitus_over_elapsed_time_including_waiting_and_breaks() {
        let mut run = ArbiRun::new("SolNode17".into(), None, None, 0.0);
        assert_eq!(run.vitus_per_hour(90.0), None, "no drones logged");
        run.mission_start = Some(60.0);
        run.drones = vec![70.0];
        assert_eq!(run.vitus_per_hour(59.0), None, "under one elapsed minute");
        let mean = Vitus::expected(&run.drones, 0, false, 0.0).mean;
        let pace = run.vitus_per_hour(90.0).unwrap();
        assert!((pace - mean * 3600.0 / 90.0).abs() < 1e-9);

        run.drones.push(200.0);
        run.pauses = vec![(400.0, 460.0)];
        assert_eq!(run.active_secs(30.0), 0.0);
        assert_eq!(run.active_secs(500.0), 380.0);
        let pace = run.vitus_per_hour(500.0).unwrap();
        let mean = Vitus::expected(&run.drones, 0, false, 0.0).mean;
        assert!((pace - mean * 3600.0 / 500.0).abs() < 1e-9);

        run.extracted = Some(500.0);
        assert_eq!(run.vitus_per_hour(600.0), Some(pace), "time stops at extraction");
    }

    #[test]
    fn tells_how_crowded_the_fight_has_been_so_far() {
        let mut run = ArbiRun::new("SolNode17".into(), None, None, 0.0);
        assert_eq!(run.crowded("Survival"), None);
        run.live_seconds[10] = 30.0;
        run.live_seconds[31] = 90.0;
        assert_eq!(run.crowded("Survival"), Some((30, 0.75)));
        assert_eq!(run.crowded("Defense"), Some((15, 0.75)));
        assert_eq!(run.crowded("Survival").unwrap().1, run.record(Utc::now()).saturation("Survival").above);
    }

    #[test]
    fn runs_saved_before_the_flag_still_load() {
        let json = r#"{"ended_at":"2026-11-30T19:50:09Z","node":"ClanNode21","name":null,"duration":60.0,"drones":[],"despawned":0}"#;
        let record: ArbiRecord = serde_json::from_str(json).unwrap();
        assert!(record.completed);
        assert_eq!(record.enemies, None);
        assert_eq!(record.vitus(), None);
        assert_eq!(record.active_secs(), 60.0);
    }

    #[test]
    fn leaves_companions_and_agents_that_never_tick_out_of_the_enemies() {
        assert!(!Spawn::parse("KubrowPetAgent0 Live 0 Spawned 0 Ignored Ticking 0 MonitoredTicking 0").unwrap().enemy);
        assert!(!Spawn::parse("SentinelAgent3 Live 1 MonitoredTicking 0").unwrap().enemy);
        assert!(!Spawn::parse("AutoTurretAgent3 Live 1 MonitoredTicking 0").unwrap().enemy);
        let ignored = Spawn::parse("InfestedChargerAgent5 Live 4 Spawned 3 Ignored Ticking 2 MonitoredTicking 2").unwrap();
        assert!(ignored.ignored && ignored.ticking == Some(2));

        let mut run = ArbiRun::new("ClanNode21".into(), None, None, 0.0);
        for ev in [
            spawn(1.0, "InfestedChargerAgent5 Live 1 Spawned 1 Ticking 1 MonitoredTicking 1"),
            // The charger ticked (1 → 2); the crate didn't (2 → 2).
            spawn(2.0, "CorpusCrateAgent6 Live 2 Spawned 2 Ticking 2 MonitoredTicking 2"),
            spawn(3.0, "InfestedChargerAgent7 Live 3 Spawned 3 Ticking 2 MonitoredTicking 2"),
            spawn(4.0, "CorpusEliteShieldDroneAgent8 Live 4 Spawned 4 Ticking 3 MonitoredTicking 3"),
            spawn(5.0, "InfestedChargerAgent9 Live 4 Spawned 3 Ignored Ticking 3 MonitoredTicking 3"),
            spawn(6.0, "KubrowPetAgent0 Live 5 MonitoredTicking 4"),
        ] {
            run.apply(&ev);
        }
        // Two chargers and the drone; the ignored charger, the crate and the pet don't count.
        assert_eq!(run.enemies(), 3);
        assert_eq!(run.drones, vec![4.0]);
        let record = run.record(Utc::now());
        assert_eq!(record.composition, vec![("InfestedChargerAgent".into(), 2), (DRONE_AGENT.into(), 1)]);
    }

    #[test]
    fn times_the_fight_from_its_start_to_extraction_without_the_breaks() {
        let mut run = ArbiRun::new("ClanNode4".into(), None, None, 100.0);
        for ev in [
            at(110.0, ArbiStep::Fighting { begins: true }),
            drone(150.0),
            spawn(160.0, "InfestedChargerAgent1 Live 1 MonitoredTicking 10"),
            spawn(170.0, "InfestedChargerAgent2 Live 1 MonitoredTicking 20"),
            at(400.0, ArbiStep::Rotation { pause: true }),
            at(410.0, ArbiStep::Rotation { pause: true }),
            at(430.0, ArbiStep::Fighting { begins: false }),
            drone(500.0),
            drone(600.0),
            at(700.0, ArbiStep::Rotation { pause: true }),
            at(720.0, ArbiStep::Extracted),
            LogEvent::ArbitrationEnded { at: 721.0, completed: true },
        ] {
            run.apply(&ev);
        }
        assert_eq!(run.rotations, vec![300.0, 600.0]);
        let r = run.record(Utc::now());
        assert_eq!(r.total_secs(), 610.0);
        // 30 s at the first reward, 20 s at the last until extraction.
        assert_eq!(r.active_secs(), 560.0);
        assert_eq!(r.drones_per_rotation(), vec![1, 2]);
        assert_eq!(r.enemies_per_rotation, vec![3, 2]);
        assert_eq!(r.rotation_phases().iter().map(|p| p.2).collect::<Vec<_>>(), vec![290.0, 270.0]);
        // 10 s at 10 enemies between the two samples.
        assert_eq!(r.live_seconds[10], 10.0);
        let c = r.cadence();
        assert_eq!(c.dry, 1.0);
        assert_eq!(c.peak_10s, 1);
    }

    #[test]
    fn an_aborted_load_is_empty() {
        let mut run = ArbiRun::new("ClanNode21".into(), None, None, 0.0);
        run.apply(&LogEvent::ArbitrationEnded { at: 5.0, completed: false });
        assert!(run.is_empty());
    }

    #[test]
    fn estimates_vitus_from_rotations_and_drones() {
        // Four rotations: 4 + 3 × 4 × 0.07 = 4.84; 100 blessed drones: 15 drops × 2.36 = 35.4.
        let v = Vitus::expected(&[60.0; 100], 4, false, 0.0);
        assert!((v.mean - 40.24).abs() < 1e-9, "{v:?}");
        let (low, high) = v.likely();
        assert!(low < 40 && high > 40);
        assert_eq!(v.luck(40), 3);
        assert_eq!(v.luck(0), 0);
        assert_eq!(v.luck(200), 6);
        // Mirror Defense's bonus is two.
        assert!((Vitus::expected(&[], 4, true, 0.0).mean - 4.56).abs() < 1e-9);
        // Kelashin's +30 %: 100 blessed drones drop at 19.5 %.
        assert_eq!(dark_sector_bonus(Some("Kelashin (Neptune) - Arbitration")), 0.3);
        assert_eq!(dark_sector_bonus(Some("Casta (Ceres) - Arbitration")), 0.0);
        assert_eq!(dark_sector_bonus(None), 0.0);
        assert!((Vitus::expected(&[60.0; 100], 0, false, 0.3).mean - 19.5 * 2.36).abs() < 1e-9);
    }

    #[test]
    fn names_agents_in_words() {
        assert_eq!(words("SlowBombBipedAgent"), "Slow Bomb Biped");
        assert_eq!(words("CorpusEliteShieldDroneAgent"), "Corpus Elite Shield Drone");
        assert_eq!(words("InfestedCorpusShipSurvival"), "Infested Corpus Ship Survival");
    }

    #[test]
    fn reads_the_lines_that_shape_the_fight() {
        let fighting = |begins| Some(ArbiStep::Fighting { begins });
        assert_eq!(step("1.0 Script [Info]: SurvivalMission.lua: Survival: Starting survival"), fighting(true));
        assert_eq!(step("1.0 Script [Info]: WaveDefend.lua: Defense wave: 1"), fighting(true));
        assert_eq!(step("1.0 Script [Info]: WaveDefend.lua: Defense wave: 12"), fighting(false));
        assert_eq!(step("1.0 Script [Info]: Disruption: State change: ARTIFACT_ROUND"), fighting(true));
        assert_eq!(step("1.0 Script [Info]: SurvivalMission.lua: Survival: Gave reward tier 1 at 300.27"), Some(ArbiStep::Rotation { pause: false }));
        assert_eq!(step("1.0 Script [Info]: EndOfMatch.lua: RewardUtilities: Gave reward tier 0"), None);
        assert_eq!(step("1.0 Script [Info]: Created /Lotus/Interface/DefenseReward.swf"), Some(ArbiStep::Rotation { pause: true }));
        assert_eq!(step("1.0 Script [Info]: Disruption: State change: ARTIFACT_ROUND_DONE"), Some(ArbiStep::Rotation { pause: true }));
        assert_eq!(step("1.0 Script [Info]: ExtractionTimer.lua: EOM: All players extracting"), Some(ArbiStep::Extracted));
        assert_eq!(step("1.0 Script [Info]: PurifyMission.lua: ModeState = 3 (ModeState)"), Some(ArbiStep::Paused));
    }
}
