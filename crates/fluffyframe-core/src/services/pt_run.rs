//! Profit-Taker (Orb Vallis heist bounty, phase 4) runs from EE.log: the
//! fight's phases, shield element switches and limb breaks, kept once the
//! run ends (no original).
//!
//! The fight's script and the boss's AI log every step (`CamperHeistOrbFight.lua`,
//! `ArachnoidCamperScript.lua`, `Camper->…`). The shield's switches to a new
//! weak element are logged, its final break isn't: a phase's shield time
//! runs to its first limb break.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// The job that is the fight (`EidolonMissions.lua - ActiveJob is …`).
const JOB: &str = "/Jobs/Heists/HeistProfitTakerBountyFour";
const ACTIVE_JOB: &str = "EidolonMissions.lua - ActiveJob is ";
/// The job's start (`EidolonMissions.lua - Starting job PROFIT-TAKER - PHASE 4`;
/// the name is translated).
const JOB_STARTED: &str = "EidolonMissions.lua - Starting job ";
/// `Orb Fight - Starting first attack Orb phase` (first, second, third, final).
const ATTACK_PHASE: &str = "Orb Fight - Starting ";
const ATTACK_SUFFIX: &str = " attack Orb phase";
/// `Orb Fight - Starting first Destroy Pylons phase`.
const PYLON_SUFFIX: &str = " Destroy Pylons phase";
/// `Camper->SwitchShieldVulnerability() - Switching shield damage vulnerability type to DT_FIRE`.
const SHIELD: &str = "Switching shield damage vulnerability type to ";
/// `Camper->DestroyLeg() - Leg freshly destroyed at part: ARM_RIGHT`.
const LIMB: &str = "Leg freshly destroyed at part: ";
const KILLED: &str = "ArachnoidCamperScript.lua: CamperPreDeath";

/// A step of the fight, as the log shows it.
#[derive(Debug, Clone, PartialEq)]
pub enum PtEvent {
    /// The bounty started (in the Vallis).
    Started,
    AttackPhase,
    PylonPhase,
    /// The shield's weak element changed (`DT_FIRE`).
    Shield(String),
    /// A limb broke (`ARM_RIGHT`, `LEG_LEFT`…).
    Limb(String),
    Killed,
}

/// Follows the log for Profit-Taker: which job is active and whether its
/// fight is on.
#[derive(Debug, Default)]
pub struct PtLines {
    job: bool,
    fighting: bool,
}

impl PtLines {
    /// The fight's event on `line`, if any. `ended` is the mission's end
    /// (returning to Fortuna or aborting): no fight after it.
    pub fn parse(&mut self, line: &str, ended: bool) -> Option<PtEvent> {
        if ended {
            self.job = false;
            self.fighting = false;
            return None;
        }
        if let Some((_, job)) = line.split_once(ACTIVE_JOB) {
            self.job = job.trim().ends_with(JOB);
            return None;
        }
        if line.contains(JOB_STARTED) && self.job {
            self.fighting = true;
            return Some(PtEvent::Started);
        }
        if !self.fighting {
            return None;
        }
        if let Some((_, rest)) = line.split_once(ATTACK_PHASE) {
            return if rest.trim_end().ends_with(ATTACK_SUFFIX) {
                Some(PtEvent::AttackPhase)
            } else if rest.trim_end().ends_with(PYLON_SUFFIX) {
                Some(PtEvent::PylonPhase)
            } else {
                None
            };
        }
        if let Some((_, element)) = line.split_once(SHIELD) {
            return Some(PtEvent::Shield(element.trim().to_string()));
        }
        if let Some((_, part)) = line.split_once(LIMB) {
            return Some(PtEvent::Limb(part.trim().to_string()));
        }
        if line.contains(KILLED) {
            self.fighting = false;
            self.job = false;
            return Some(PtEvent::Killed);
        }
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PhaseKind {
    Attack,
    Pylons,
}

/// A shield element switch or limb break: what, and when (seconds into the run).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub what: String,
    pub at: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PtPhase {
    pub kind: PhaseKind,
    /// Seconds into the run.
    pub start: f64,
    /// Attack phases end with their last limb, pylon phases when the next
    /// attack starts.
    pub end: Option<f64>,
    /// The shield's weak elements in turn. The first can predate the phase:
    /// the shield comes back during the pylons and can be hit then.
    #[serde(default)]
    pub shields: Vec<Mark>,
    #[serde(default)]
    pub limbs: Vec<Mark>,
}

impl PtPhase {
    pub fn duration(&self) -> Option<f64> {
        self.end.map(|e| e - self.start)
    }

    /// Phase start to the first limb break: the shield, and the first limb.
    pub fn shield_time(&self) -> Option<f64> {
        self.limbs.first().map(|l| l.at - self.start)
    }

    /// First limb break to the last.
    pub fn limbs_time(&self) -> Option<f64> {
        Some(self.limbs.last()?.at - self.limbs.first()?.at)
    }

    /// Each shield element and how long it was the weak one: to the next
    /// switch, the last to the first limb break.
    pub fn shield_elements(&self) -> Vec<(&str, Option<f64>)> {
        let first_limb = self.limbs.first().map(|l| l.at);
        self.shields
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let until = self.shields.get(i + 1).map(|n| n.at).or(first_limb);
                (s.what.as_str(), until.map(|u| u - s.at))
            })
            .collect()
    }

    /// Each limb and the time since the one before (the first: since the
    /// phase started).
    pub fn limb_breaks(&self) -> Vec<(&str, f64)> {
        let mut prev = self.start;
        self.limbs
            .iter()
            .map(|l| {
                let gap = l.at - prev;
                prev = l.at;
                (l.what.as_str(), gap)
            })
            .collect()
    }
}

/// A finished Profit-Taker run, as saved for the run analyzer. Times are
/// seconds from the bounty's start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PtRecord {
    pub ended_at: DateTime<Utc>,
    /// Killed, not aborted.
    pub completed: bool,
    /// When the first attack phase started.
    pub fight_start: Option<f64>,
    /// When it died.
    pub killed: Option<f64>,
    /// When the run ended (the kill, or the last step seen).
    pub duration: f64,
    pub phases: Vec<PtPhase>,
}

impl PtRecord {
    /// Bounty start to the first attack.
    pub fn pre_fight(&self) -> Option<f64> {
        self.fight_start
    }

    /// First attack to the kill.
    pub fn fight(&self) -> Option<f64> {
        Some(self.killed? - self.fight_start?)
    }

    fn sum(&self, kind: PhaseKind, f: impl Fn(&PtPhase) -> Option<f64>) -> f64 {
        self.phases.iter().filter(|p| p.kind == kind).filter_map(f).sum()
    }

    pub fn shields_total(&self) -> f64 {
        self.sum(PhaseKind::Attack, PtPhase::shield_time)
    }

    pub fn limbs_total(&self) -> f64 {
        self.sum(PhaseKind::Attack, PtPhase::limbs_time)
    }

    pub fn pylons_total(&self) -> f64 {
        self.sum(PhaseKind::Pylons, PtPhase::duration)
    }

    /// Last limb of the final phase to the kill.
    pub fn body(&self) -> Option<f64> {
        let last = self.phases.iter().rev().find(|p| p.kind == PhaseKind::Attack)?;
        Some(self.killed? - last.end?)
    }
}

/// A Profit-Taker run being played.
#[derive(Debug, Clone)]
pub struct PtRun {
    /// Log time the bounty started.
    started: f64,
    /// Log time last seen.
    last: f64,
    fight_start: Option<f64>,
    killed: Option<f64>,
    phases: Vec<PtPhase>,
    /// Shield switches waiting for the next attack phase.
    pending: Vec<Mark>,
}

impl PtRun {
    pub fn new(at: f64) -> Self {
        Self { started: at, last: at, fight_start: None, killed: None, phases: Vec::new(), pending: Vec::new() }
    }

    /// Applies a fight step at log time `at`; returns true when it was the kill.
    pub fn apply(&mut self, at: f64, ev: &PtEvent) -> bool {
        self.last = self.last.max(at);
        let t = at - self.started;
        match ev {
            PtEvent::Started => {}
            PtEvent::AttackPhase | PtEvent::PylonPhase => {
                if let Some(prev) = self.phases.last_mut()
                    && prev.kind == PhaseKind::Pylons
                {
                    prev.end = Some(t);
                }
                let kind = if *ev == PtEvent::AttackPhase { PhaseKind::Attack } else { PhaseKind::Pylons };
                let mut shields = Vec::new();
                if kind == PhaseKind::Attack {
                    shields = std::mem::take(&mut self.pending);
                    if self.fight_start.is_none() {
                        // The orb's first shield, set as it spawned, counts
                        // from the fight's start.
                        self.fight_start = Some(t);
                        shields.iter_mut().for_each(|s| s.at = s.at.max(t));
                    }
                }
                self.phases.push(PtPhase { kind, start: t, end: None, shields, limbs: Vec::new() });
            }
            PtEvent::Shield(element) => {
                let mark = Mark { what: element.clone(), at: t };
                match self.phases.last_mut() {
                    // A switch once the limbs break is the shield coming back.
                    Some(p) if p.kind == PhaseKind::Attack && p.limbs.is_empty() => p.shields.push(mark),
                    _ => self.pending.push(mark),
                }
            }
            PtEvent::Limb(part) => {
                if let Some(p) = self.phases.last_mut().filter(|p| p.kind == PhaseKind::Attack) {
                    p.limbs.push(Mark { what: part.clone(), at: t });
                    p.end = Some(t);
                }
            }
            PtEvent::Killed => {
                self.killed = Some(t);
                return true;
            }
        }
        false
    }

    /// Worth saving: the boss died, or the fight got as far as a phase.
    pub fn progressed(&self) -> bool {
        self.killed.is_some() || !self.phases.is_empty()
    }

    /// The run as kept once it ended.
    pub fn record(&self, ended_at: DateTime<Utc>) -> PtRecord {
        PtRecord {
            ended_at,
            completed: self.killed.is_some(),
            fight_start: self.fight_start,
            killed: self.killed,
            duration: self.killed.unwrap_or(self.last - self.started),
            phases: self.phases.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fight's lines from a real run's EE.log, trimmed.
    const RUN: &str = "\
2297.785 Script [Info]: EidolonMissions.lua: EidolonMissions.lua - ActiveJob is /Lotus/Types/Gameplay/Venus/Jobs/Heists/HeistProfitTakerBountyFour
2301.774 Script [Info]: EidolonMissions.lua: EidolonMissions.lua - Starting job PROFIT-TAKER - PHASE 4
2309.776 AI [Info]: Camper->SwitchShieldVulnerability() - Switching shield damage vulnerability type to DT_ELECTRICITY
2309.777 Script [Info]: CamperHeistOrbFight.lua: Orb Fight - Starting find Orb phase
2315.334 Script [Info]: CamperHeistOrbFight.lua: Orb Fight - Starting first attack Orb phase
2323.445 AI [Info]: Camper->SwitchShieldVulnerability() - Switching shield damage vulnerability type to DT_FIRE
2332.616 AI [Info]: Camper->DestroyLeg() - Leg freshly destroyed at part: ARM_RIGHT
2333.214 AI [Info]: Camper->DestroyLeg() - Leg freshly destroyed at part: ARM_LEFT
2341.634 AI [Info]: Camper->DestroyLeg() - Leg freshly destroyed at part: LEG_RIGHT
2345.652 AI [Info]: Camper->DestroyLeg() - Leg freshly destroyed at part: LEG_LEFT
2348.444 Script [Info]: CamperHeistOrbFight.lua: Orb Fight - Starting first Destroy Pylons phase
2370.819 Script [Info]: CamperHeistOrbFight.lua: Orb Fight - Starting second attack Orb phase
2380.680 AI [Info]: Camper->DestroyLeg() - Leg freshly destroyed at part: ARM_RIGHT
2384.369 AI [Info]: Camper->DestroyLeg() - Leg freshly destroyed at part: LEG_RIGHT
2418.944 AI [Info]: Camper->SwitchShieldVulnerability() - Switching shield damage vulnerability type to DT_POISON
2443.933 AI [Info]: Camper->SwitchShieldVulnerability() - Switching shield damage vulnerability type to DT_CORROSIVE
2444.138 Script [Info]: CamperHeistOrbFight.lua: Orb Fight - Starting final attack Orb phase
2457.796 AI [Info]: Camper->DestroyLeg() - Leg freshly destroyed at part: ARM_RIGHT
2462.068 AI [Info]: Camper->DestroyLeg() - Leg freshly destroyed at part: LEG_LEFT
2464.386 Script [Info]: ArachnoidCamperScript.lua: CamperPreDeath - ArachnoidCamperAvatar116 @ Vector(-880.787, 13.445, -837.396)
2504.664 Sys [Info]: EOM missionLocationUnlocked=1";

    fn time(line: &str) -> f64 {
        line.split_whitespace().next().unwrap().parse().unwrap()
    }

    #[test]
    fn reads_a_fight() {
        let mut lines = PtLines::default();
        let mut run: Option<PtRun> = None;
        let mut killed = false;
        for line in RUN.lines() {
            let Some(ev) = lines.parse(line, line.contains("EOM ")) else { continue };
            if ev == PtEvent::Started {
                run = Some(PtRun::new(time(line)));
            }
            killed |= run.as_mut().unwrap().apply(time(line), &ev);
        }
        assert!(killed);
        let r = run.unwrap().record(Utc::now());
        let close = |a: Option<f64>, b: f64| assert!((a.unwrap() - b).abs() < 1e-6, "{a:?} != {b}");
        assert!(r.completed);
        close(r.pre_fight(), 2315.334 - 2301.774);
        close(r.fight(), 2464.386 - 2315.334);
        let kinds: Vec<_> = r.phases.iter().map(|p| p.kind).collect();
        assert_eq!(kinds, [PhaseKind::Attack, PhaseKind::Pylons, PhaseKind::Attack, PhaseKind::Attack]);
        // The shield set before the fight is the first phase's; the one
        // during the pylons, the final phase's.
        let first = &r.phases[0];
        assert_eq!(first.shields.iter().map(|s| s.what.as_str()).collect::<Vec<_>>(), ["DT_ELECTRICITY", "DT_FIRE"]);
        close(first.shield_elements()[0].1, 2323.445 - 2315.334);
        close(first.shield_time(), 2332.616 - 2315.334);
        close(first.limbs_time(), 2345.652 - 2332.616);
        close(r.phases[1].duration(), 2370.819 - 2348.444);
        // Restored during the pylons: timed from its own switch.
        assert_eq!(r.phases[3].shields[0].what, "DT_POISON");
        close(r.phases[3].shield_elements()[0].1, 2443.933 - 2418.944);
        close(r.body(), 2464.386 - 2462.068);
    }

    #[test]
    fn other_bounties_are_not_the_fight() {
        let mut lines = PtLines::default();
        let job = "1.0 Script [Info]: EidolonMissions.lua: EidolonMissions.lua - ActiveJob is /Lotus/Types/Gameplay/Venus/Jobs/Heists/HeistProfitTakerBountyThree";
        assert_eq!(lines.parse(job, false), None);
        assert_eq!(lines.parse("2.0 Script [Info]: EidolonMissions.lua: EidolonMissions.lua - Starting job PROFIT-TAKER - PHASE 3", false), None);
    }
}
