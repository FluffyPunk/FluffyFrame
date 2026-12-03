//! Eidolon hunts (Plains of Eidolon) from EE.log: each Eidolon's spawn, limb
//! (synovia) breaks, capture and the shrine between them, kept once the hunt
//! ends (no original).
//!
//! The Eidolons' own scripts log it all (`TeralystEncounter.lua`,
//! `TeralystAvatarScript.lua`). Timings follow the community's Idalon
//! analyzer, checked against it to the millisecond: the game's fixed delays
//! (an Eidolon can't lose its next limb for 17.186 s after one breaks; its
//! arcane drops 15 s after the capture) are taken out, so what's left is the
//! squad's time. Only captures are seen so far: an Eidolon not captured
//! shows as such, killed or gone.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Leaving a town's gate for its open world (Cetus, and Fortuna too).
const TRANSITION: &str = "EidolonMP.lua: TryEidolonTransition";
/// In the Plains, loaded.
const ARRIVED: &str = "EIDOLONMP: Finalize Eidolon transition";
/// Night falls: the Teralyst is on its way.
const NIGHT: &str = "TeralystEncounter.lua: Starting Teralyst Encounter";
/// Heading back to the town…
const LEAVING: &str = "EIDOLONMP: Going back to hub";
/// …and in it: the town's door opens again.
const IN_TOWN: &str = "EIDOLONMP: EnableDoor(TOWN,true)";
/// The Eidolon's agent (`OnAgentCreated /Npc/SentientTeralystBigAgent156 …`).
const AGENT: &str = "OnAgentCreated /Npc/SentientTeralyst";
/// The night's Teralyst walking in (shrine Eidolons appear at once).
const TERALYST_SPAWNED: &str = "TeralystEncounter.lua: Teralyst spawned";
const LIMB: &str = "TeralystAvatarScript.lua: Weakpoint Destroyed";
const CAPTURED: &str = "TeralystAvatarScript.lua: Teralyst Captured";
/// The capture's arcane hitting the ground, 15 s after the capture.
const ARCANE: &str = "Snapping pickup to ground (DefaultArcanePickup)";
const SHRINE: &str = "TeralystEncounter.lua: Shrine enabled";
const SHARD: &str = "TeralystEncounter.lua: A shard has been put in the Eidolon Shrine";

/// After a limb breaks, the next can't break for this long: the Wailing
/// Song, and the shield coming back. The log shows no shield breaks, so a
/// limb's time is what's left of the gap: breaking the shield and the limb.
pub const LIMB_LOCKOUT: f64 = 17.186;
/// The last limb to the capture's arcane, at the fastest: the Swan Song,
/// the capture, the drop.
pub const CAPSHOT_LOCKOUT: f64 = 63.099;
/// The capture to its arcane, when the arcane wasn't seen.
const ARCANE_DELAY: f64 = 15.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EidolonKind {
    Teralyst,
    Gantulyst,
    Hydrolyst,
}

/// A step of a hunt, as the log shows it.
#[derive(Debug, Clone, PartialEq)]
pub enum EidolonEvent {
    Transition,
    Arrived,
    Night,
    Leaving,
    InTown,
    Appeared(EidolonKind),
    Spawned,
    Limb,
    Captured,
    Arcane,
    Shrine,
    Shard,
}

/// The hunt's event on `line`, if any.
pub fn parse_line(line: &str) -> Option<EidolonEvent> {
    use EidolonEvent::*;
    if let Some((_, agent)) = line.split_once(AGENT) {
        let kind = if agent.starts_with("BigAgent") {
            EidolonKind::Gantulyst
        } else if agent.starts_with("RainAgent") {
            EidolonKind::Hydrolyst
        } else if agent.starts_with("Agent") {
            EidolonKind::Teralyst
        } else {
            return None;
        };
        return Some(Appeared(kind));
    }
    [
        (TRANSITION, Transition),
        (ARRIVED, Arrived),
        (NIGHT, Night),
        (LEAVING, Leaving),
        (IN_TOWN, InTown),
        (TERALYST_SPAWNED, Spawned),
        (LIMB, Limb),
        (CAPTURED, Captured),
        (ARCANE, Arcane),
        (SHRINE, Shrine),
        (SHARD, Shard),
    ]
    .into_iter()
    .find_map(|(marker, ev)| line.contains(marker).then_some(ev))
}

/// One Eidolon of a hunt. Times are seconds from leaving the town.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Eidolon {
    pub kind: EidolonKind,
    /// Its agent created: the night's start, or the shrine's summoning.
    pub appeared: f64,
    /// Out and attackable.
    pub spawned: f64,
    /// Each limb break.
    #[serde(default)]
    pub limbs: Vec<f64>,
    pub captured: Option<f64>,
    /// Its capture's arcane dropping.
    #[serde(default)]
    pub arcane: Option<f64>,
    /// The shrine before it (shrine Eidolons): enabled, then the shard.
    pub shrine: Option<f64>,
    pub shard: Option<f64>,
}

impl Eidolon {
    /// Spawn to the first limb: the "water limb".
    pub fn water_limb(&self) -> Option<f64> {
        Some(self.limbs.first()? - self.spawned)
    }

    /// Each later limb: its time beyond the lockout after the one before.
    pub fn limb_breaks(&self) -> Vec<f64> {
        self.limbs.windows(2).map(|w| w[1] - w[0] - LIMB_LOCKOUT).collect()
    }

    pub fn last_limb(&self) -> Option<f64> {
        self.limbs.last().copied()
    }

    /// The capture's arcane, or 15 s after the capture when it wasn't seen.
    pub fn arcane_at(&self) -> Option<f64> {
        self.arcane.or(self.captured.map(|c| c + ARCANE_DELAY))
    }

    /// The last limb to the capture, beyond the fastest it can be.
    pub fn capshot(&self) -> Option<f64> {
        Some(self.arcane_at()? - self.last_limb()? - CAPSHOT_LOCKOUT)
    }

    /// The previous Eidolon's arcane to the shrine being usable, and the
    /// shard going in after it.
    pub fn shrine_time(&self, prev_arcane: Option<f64>) -> Option<(f64, Option<f64>)> {
        Some((self.shrine? - prev_arcane?, self.shard.map(|d| d - self.shrine.unwrap_or(d))))
    }
}

/// A finished hunt, as saved for the run analyzer. Times are seconds from
/// leaving the town.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EidolonRecord {
    pub ended_at: DateTime<Utc>,
    /// In the Plains (the load from the town's gate).
    pub load: Option<f64>,
    /// Night falling.
    #[serde(default)]
    pub night: Option<f64>,
    /// Back in the town (or the last step seen).
    pub extraction: f64,
    pub eidolons: Vec<Eidolon>,
}

impl EidolonRecord {
    /// The Plains' clock: from arriving (from the gate when that wasn't seen).
    fn arrived(&self) -> f64 {
        self.load.unwrap_or(0.0)
    }

    pub fn captures(&self) -> usize {
        self.eidolons.iter().filter(|e| e.captured.is_some()).count()
    }

    /// All three captured.
    pub fn completed(&self) -> bool {
        [EidolonKind::Teralyst, EidolonKind::Gantulyst, EidolonKind::Hydrolyst]
            .iter()
            .all(|k| self.eidolons.iter().any(|e| e.kind == *k && e.captured.is_some()))
    }

    /// Night falling to the last capture's arcane.
    pub fn real_time(&self) -> Option<f64> {
        let end = self.eidolons.iter().filter_map(Eidolon::arcane_at).reduce(f64::max)?;
        Some(end - self.night.unwrap_or(self.arrived()))
    }

    /// Arriving to being back in the town.
    pub fn extraction_time(&self) -> f64 {
        self.extraction - self.arrived()
    }

    /// A time as the Plains' clock shows it (since arriving).
    pub fn since_arrival(&self, t: f64) -> f64 {
        t - self.arrived()
    }

    /// The last limb of the hunt, since arriving.
    pub fn last_limb(&self) -> Option<f64> {
        self.eidolons.iter().filter_map(Eidolon::last_limb).reduce(f64::max).map(|t| self.since_arrival(t))
    }

    pub fn median_limb_break(&self) -> Option<f64> {
        let mut all: Vec<f64> = self.eidolons.iter().flat_map(Eidolon::limb_breaks).collect();
        all.sort_by(f64::total_cmp);
        all.get(all.len().checked_sub(1)? / 2).copied()
    }

    /// The water limb's extras: the Teralyst walking in and the wait for
    /// night; a shrine Eidolon's spawn after the shard.
    pub fn water_extras(&self, i: usize) -> Vec<f64> {
        let e = &self.eidolons[i];
        match (e.kind, self.night) {
            (EidolonKind::Teralyst, Some(night)) => vec![e.spawned - night, night - self.arrived()],
            (EidolonKind::Teralyst, None) => vec![e.spawned - e.appeared],
            _ => e.shard.map(|d| e.spawned - d).into_iter().collect(),
        }
    }

    /// The arcane before `i`'s shrine.
    pub fn prev_arcane(&self, i: usize) -> Option<f64> {
        i.checked_sub(1).and_then(|p| self.eidolons[p].arcane_at())
    }
}

/// A hunt being played: from leaving the town until back in it.
#[derive(Debug, Clone)]
pub struct EidolonHunt {
    started: f64,
    last: f64,
    arrived: Option<f64>,
    night: Option<f64>,
    /// Heading back: the end comes with the town's door.
    leaving: bool,
    eidolons: Vec<Eidolon>,
    /// The shrine used since the last Eidolon: the next one's.
    shrine: (Option<f64>, Option<f64>),
}

impl EidolonHunt {
    pub fn new(at: f64) -> Self {
        Self { started: at, last: at, arrived: None, night: None, leaving: false, eidolons: Vec::new(), shrine: (None, None) }
    }

    /// Applies a step at log time `at`; returns true when it ended the hunt.
    pub fn apply(&mut self, at: f64, ev: &EidolonEvent) -> bool {
        self.last = self.last.max(at);
        let t = at - self.started;
        let current = self.eidolons.last_mut();
        match ev {
            EidolonEvent::Transition => {}
            EidolonEvent::Arrived => {
                self.arrived.get_or_insert(t);
            }
            EidolonEvent::Night => {
                self.night.get_or_insert(t);
            }
            EidolonEvent::Leaving => self.leaving = true,
            EidolonEvent::InTown => return self.leaving,
            EidolonEvent::Appeared(kind) => {
                let (shrine, shard) = std::mem::take(&mut self.shrine);
                self.eidolons.push(Eidolon {
                    kind: *kind,
                    appeared: t,
                    spawned: t,
                    limbs: Vec::new(),
                    captured: None,
                    arcane: None,
                    shrine,
                    shard,
                });
            }
            EidolonEvent::Spawned => {
                if let Some(e) = current.filter(|e| e.limbs.is_empty()) {
                    e.spawned = t;
                }
            }
            EidolonEvent::Limb => current.into_iter().for_each(|e| e.limbs.push(t)),
            EidolonEvent::Captured => current.into_iter().for_each(|e| e.captured = Some(t)),
            // Only the capture's: the first after it.
            EidolonEvent::Arcane => {
                if let Some(e) = current.filter(|e| e.captured.is_some() && e.arcane.is_none()) {
                    e.arcane = Some(t);
                }
            }
            EidolonEvent::Shrine => self.shrine.0 = Some(t),
            EidolonEvent::Shard => self.shrine.1 = Some(t),
        }
        false
    }

    /// Heading back: a mission's end now is the trip's, not an abort.
    pub fn leaving(&self) -> bool {
        self.leaving
    }

    /// Whether an Eidolon came (the hunt is shown live from then on).
    pub fn hunted(&self) -> bool {
        !self.eidolons.is_empty()
    }

    /// Whether the trip is worth saving: an Eidolon was captured. One that
    /// came and got away (or a trip cut short at the first) is no run.
    pub fn progressed(&self) -> bool {
        self.eidolons.iter().any(|e| e.captured.is_some())
    }

    pub fn record(&self, ended_at: DateTime<Utc>) -> EidolonRecord {
        EidolonRecord {
            ended_at,
            load: self.arrived,
            night: self.night,
            extraction: self.last - self.started,
            eidolons: self.eidolons.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real Tridolon hunt's EE.log lines, trimmed. Idalon's analysis of
    /// it is what the tests expect.
    const HUNT: &str = "\
6335.761 Script [Info]: EidolonMP.lua: TryEidolonTransition /Layer1/Layer2/MultiAvatarTrigger0
6340.156 Script [Info]: EidolonMP.lua: EIDOLONMP: Finalize Eidolon transition
6344.039 Script [Info]: TeralystEncounter.lua: Starting Teralyst Encounter
6344.041 AI [Info]: OnAgentCreated /Npc/SentientTeralystAgent270 Live 3 Spawned 0
6371.374 Script [Info]: TeralystEncounter.lua: Teralyst spawned
6385.016 Script [Info]: TeralystAvatarScript.lua: Weakpoint Destroyed
6410.821 Script [Info]: TeralystAvatarScript.lua: Weakpoint Destroyed
6428.200 Script [Info]: TeralystAvatarScript.lua: Weakpoint Destroyed
6446.079 Script [Info]: TeralystAvatarScript.lua: Weakpoint Destroyed
6494.878 Script [Info]: TeralystAvatarScript.lua: Teralyst Captured
6509.881 Script [Info]: SnapPickupToGround.lua: Snapping pickup to ground (DefaultArcanePickup)
6509.886 Script [Info]: SnapPickupToGround.lua: Snapping pickup to ground (SentientShardCommonPickup)
6519.608 Script [Info]: TeralystEncounter.lua: Shrine enabled
6521.572 Script [Info]: TeralystEncounter.lua: A shard has been put in the Eidolon Shrine. Shards Consumed = 1
6521.610 AI [Info]: OnAgentCreated /Npc/SentientTeralystBigAgent359 Live 11 Spawned 63
6527.284 Script [Info]: TeralystAvatarScript.lua: Weakpoint Destroyed
6545.135 Script [Info]: TeralystAvatarScript.lua: Weakpoint Destroyed
6564.052 Script [Info]: TeralystAvatarScript.lua: Weakpoint Destroyed
6583.533 Script [Info]: TeralystAvatarScript.lua: Weakpoint Destroyed
6601.227 Script [Info]: TeralystAvatarScript.lua: Weakpoint Destroyed
6619.880 Script [Info]: TeralystAvatarScript.lua: Weakpoint Destroyed
6668.559 Script [Info]: TeralystAvatarScript.lua: Teralyst Captured
6683.559 Script [Info]: SnapPickupToGround.lua: Snapping pickup to ground (DefaultArcanePickup)
6695.964 Script [Info]: TeralystEncounter.lua: Shrine enabled
6697.339 Script [Info]: TeralystEncounter.lua: A shard has been put in the Eidolon Shrine. Shards Consumed = 1
6697.966 AI [Info]: OnAgentCreated /Npc/SentientTeralystRainAgent439 Live 16 Spawned 119
6711.412 Script [Info]: TeralystAvatarScript.lua: Weakpoint Destroyed
6729.292 Script [Info]: TeralystAvatarScript.lua: Weakpoint Destroyed
6747.112 Script [Info]: TeralystAvatarScript.lua: Weakpoint Destroyed
6765.715 Script [Info]: TeralystAvatarScript.lua: Weakpoint Destroyed
6783.611 Script [Info]: TeralystAvatarScript.lua: Weakpoint Destroyed
6801.492 Script [Info]: TeralystAvatarScript.lua: Weakpoint Destroyed
6850.088 Script [Info]: TeralystAvatarScript.lua: Teralyst Captured
6865.092 Script [Info]: SnapPickupToGround.lua: Snapping pickup to ground (DefaultArcanePickup)
6872.768 Script [Info]: EidolonMP.lua: EIDOLONMP: Going back to hub
6872.779 Sys [Info]: EOM missionLocationUnlocked=1
6873.420 Script [Info]: EidolonMP.lua: EIDOLONMP: EnableDoor(TOWN,true)";

    fn hunt() -> EidolonRecord {
        let mut hunt: Option<EidolonHunt> = None;
        let mut ended = false;
        for line in HUNT.lines() {
            let Some(ev) = parse_line(line) else { continue };
            let at: f64 = line.split_whitespace().next().unwrap().parse().unwrap();
            ended |= hunt.get_or_insert_with(|| EidolonHunt::new(at)).apply(at, &ev);
        }
        assert!(ended);
        hunt.unwrap().record(Utc::now())
    }

    /// Rounded to the millisecond, as Idalon shows them.
    fn ms(v: f64) -> i64 {
        (v * 1000.0).round() as i64
    }

    #[test]
    fn matches_idalon() {
        let r = hunt();
        assert!(r.completed());
        assert_eq!(ms(r.real_time().unwrap()), 521_053);
        assert_eq!(ms(r.extraction_time()), 533_264);
        assert_eq!(ms(r.last_limb().unwrap()), 461_336);
        assert_eq!(ms(r.median_limb_break().unwrap()), 695);
        let [t, g, h] = &r.eidolons[..] else { panic!("three Eidolons") };
        assert_eq!((t.kind, g.kind, h.kind), (EidolonKind::Teralyst, EidolonKind::Gantulyst, EidolonKind::Hydrolyst));

        assert_eq!(ms(t.water_limb().unwrap()), 13_642);
        assert_eq!(r.water_extras(0).into_iter().map(ms).collect::<Vec<_>>(), [27_335, 3_883]);
        assert_eq!(t.limb_breaks().into_iter().map(ms).collect::<Vec<_>>(), [8_619, 193, 693]);
        assert_eq!(ms(t.capshot().unwrap()), 703);
        assert_eq!(ms(r.since_arrival(t.last_limb().unwrap())), 105_923);

        assert_eq!(ms(g.water_limb().unwrap()), 5_674);
        assert_eq!(r.water_extras(1).into_iter().map(ms).collect::<Vec<_>>(), [38]);
        assert_eq!(g.limb_breaks().into_iter().map(ms).collect::<Vec<_>>(), [665, 1_731, 2_295, 508, 1_467]);
        assert_eq!(ms(g.capshot().unwrap()), 580);
        let (shrine, shard) = g.shrine_time(r.prev_arcane(1)).unwrap();
        assert_eq!((ms(shrine), ms(shard.unwrap())), (9_727, 1_964));

        assert_eq!(ms(h.water_limb().unwrap()), 13_446);
        assert_eq!(r.water_extras(2).into_iter().map(ms).collect::<Vec<_>>(), [627]);
        assert_eq!(h.limb_breaks().into_iter().map(ms).collect::<Vec<_>>(), [694, 634, 1_417, 710, 695]);
        assert_eq!(ms(h.capshot().unwrap()), 501);
        let (shrine, shard) = h.shrine_time(r.prev_arcane(2)).unwrap();
        assert_eq!((ms(shrine), ms(shard.unwrap())), (12_405, 1_375));
    }

    #[test]
    fn a_hunt_saved_before_arcanes_still_loads() {
        let json = r#"{"ended_at":"2026-11-30T22:13:09Z","load":4.395,"extraction":537.0,"eidolons":[
            {"kind":"teralyst","appeared":8.28,"spawned":35.61,"limbs":[49.25],"vulnerable":[],"swan_song_done":null,
             "captured":159.117,"shrine":null,"shard":null}]}"#;
        let r: EidolonRecord = serde_json::from_str(json).unwrap();
        assert_eq!(r.eidolons[0].arcane_at(), Some(159.117 + ARCANE_DELAY));
    }

    #[test]
    fn other_sentients_are_not_eidolons() {
        assert_eq!(parse_line("1.0 AI [Info]: OnAgentCreated /Npc/SentientVomvalystAgent12 Live 1"), None);
    }
}
