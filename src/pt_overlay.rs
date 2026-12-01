//! The in-game panel for the Profit-Taker fight being played: each phase's
//! shield elements and limbs as they break, the pylons, and the kill, timed
//! like the Runs view (see `pt_run`). Redrawn when a step happens; after the
//! kill it shows the result for a few seconds.

use std::time::Duration;

use fluffyframe_core::config::settings::OverlayKind;
use fluffyframe_core::services::pt_run::{Mark, PhaseKind, PtPhase, PtRecord};
use fluffyframe_overlay::overlay::{Badge, Line, Panel};

use crate::components::format::precise;
use crate::i18n::{tr, trf};
use crate::ipc::Backend;
use crate::stores::AppState;

/// Hidden after this without a step (the log missed the run's end).
const SHOW_FOR: Duration = Duration::from_secs(10 * 60);
/// The result after the kill.
const RESULT_FOR: Duration = Duration::from_secs(20);

const GOOD: [u8; 4] = [74, 222, 128, 255];
const MUTED: [u8; 4] = [148, 148, 160, 255];

/// A shield damage type (`DT_FIRE`) by its in-game name.
pub fn element(dt: &str) -> String {
    match dt {
        "DT_FIRE" => tr("Heat"),
        "DT_FREEZE" => tr("Cold"),
        "DT_ELECTRICITY" => tr("Electricity"),
        "DT_POISON" => tr("Toxin"),
        "DT_EXPLOSION" => tr("Blast"),
        "DT_CORROSIVE" => tr("Corrosive"),
        "DT_GAS" => tr("Gas"),
        "DT_MAGNETIC" => tr("Magnetic"),
        "DT_RADIATION" => tr("Radiation"),
        "DT_VIRAL" => tr("Viral"),
        "DT_IMPACT" => tr("Impact"),
        "DT_PUNCTURE" => tr("Puncture"),
        "DT_SLASH" => tr("Slash"),
        other => return other.trim_start_matches("DT_").to_string(),
    }
    .to_string()
}

pub fn limb(part: &str) -> String {
    match part {
        "ARM_LEFT" => tr("Left arm"),
        "ARM_RIGHT" => tr("Right arm"),
        "LEG_LEFT" => tr("Left leg"),
        "LEG_RIGHT" => tr("Right leg"),
        other => return other.to_string(),
    }
    .to_string()
}

/// Shows the panel for the fight in play, again when it changes, and hides
/// it when the run was aborted.
pub fn update(state: &mut AppState, backend: &Backend) {
    let Some(run) = &state.pt_run else {
        if state.pt_overlay.take().is_some() {
            backend.overlay.hide();
        }
        return;
    };
    let panel = panel(run);
    if state.pt_overlay.as_ref() == Some(&panel) {
        return;
    }
    let (enabled, monitor) = {
        let s = backend.shared.settings.read().unwrap();
        (s.overlay_enabled, s.overlay_monitor.clone())
    };
    if !enabled {
        return;
    }
    let show_for = if run.killed.is_some() { RESULT_FOR } else { SHOW_FOR };
    backend.overlay.show_for(OverlayKind::ProfitTaker.id(), monitor.as_deref(), panel.clone(), show_for);
    state.pt_overlay = Some(panel);
}

/// A made-up kill in four phases, for placing and previewing the panel.
pub fn sample() -> Panel {
    let mark = |what: &str, at: f64| Mark { what: what.into(), at };
    // `gaps`: the shields gone to the first limb, then limb to limb.
    let attack = |start: f64, shields: Vec<Mark>, gaps: [f64; 4]| {
        let mut at = shields.last().map_or(start, |s| s.at + 2.3);
        let limbs: Vec<Mark> = ["LEG_LEFT", "LEG_RIGHT", "ARM_LEFT", "ARM_RIGHT"]
            .iter()
            .zip(gaps)
            .map(|(l, g)| {
                at += g;
                mark(l, at)
            })
            .collect();
        PtPhase { kind: PhaseKind::Attack, start, end: Some(at), limbs, shields }
    };
    let pylons = |start: f64, end: f64| PtPhase { kind: PhaseKind::Pylons, start, end: Some(end), shields: Vec::new(), limbs: Vec::new() };
    let run = PtRecord {
        ended_at: chrono::Utc::now(),
        completed: true,
        fight_start: Some(38.4),
        killed: Some(181.9),
        duration: 181.9,
        phases: vec![
            attack(38.4, vec![mark("DT_FIRE", 38.4), mark("DT_MAGNETIC", 40.6)], [1.9, 1.4, 2.6, 1.8]),
            pylons(51.0, 88.2),
            attack(88.2, vec![mark("DT_POISON", 88.2)], [2.2, 1.6, 1.3, 2.9]),
            attack(110.5, vec![mark("DT_FREEZE", 110.5), mark("DT_CORROSIVE", 112.9)], [1.5, 2.4, 1.7, 1.2]),
            pylons(126.0, 160.3),
            attack(160.3, vec![mark("DT_ELECTRICITY", 160.3)], [2.0, 1.8, 2.5, 1.6]),
        ],
    };
    panel(&run)
}

fn panel(run: &PtRecord) -> Panel {
    let mut lines = Vec::new();
    if let Some(pre) = run.pre_fight() {
        lines.push(trf("Pre-fight {}", &[&precise(pre)]).into());
    }
    let (mut attack, mut pylons) = (0, 0);
    for p in &run.phases {
        lines.push(Line::Gap);
        match p.kind {
            PhaseKind::Attack => {
                attack += 1;
                let badge = match p.duration().filter(|_| p.limbs.len() >= 4) {
                    Some(d) => Badge { text: precise(d), color: GOOD },
                    None => Badge { text: format!("{}/4", p.limbs.len()), color: MUTED },
                };
                lines.push(Line::Heading { text: trf("Phase {}", &[&attack]), accent: true, badges: vec![badge] });
                let shields: Vec<String> =
                    p.shield_elements().into_iter().map(|(e, t)| format!("{}\u{a0}{}", element(e), t.map_or("…".into(), precise))).collect();
                if !shields.is_empty() {
                    lines.push(trf("Shield {}", &[&shields.join("  ")]).into());
                }
                // Name and time joined by a no-break space: the line wraps between pairs.
                let limbs: Vec<String> = p.limb_breaks().into_iter().map(|(l, t)| format!("{}\u{a0}{}", limb(l), precise(t))).collect();
                if !limbs.is_empty() {
                    lines.push(limbs.join("  ").into());
                }
            }
            PhaseKind::Pylons => {
                pylons += 1;
                let badge = match p.duration() {
                    Some(d) => Badge { text: precise(d), color: GOOD },
                    None => Badge { text: "…".into(), color: MUTED },
                };
                lines.push(Line::Heading { text: trf("Pylons {}", &[&pylons]), accent: false, badges: vec![badge] });
            }
        }
    }
    if let Some(fight) = run.fight() {
        lines.push(Line::Gap);
        let body = run.body().map(|b| format!(" · {}", trf("Body {}", &[&precise(b)]))).unwrap_or_default();
        lines.push(format!("{}{body}", trf("Fight {}", &[&precise(fight)])).into());
    }
    Panel { title: tr("Profit-Taker").into(), lines }
}
