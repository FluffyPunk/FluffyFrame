//! The in-game panel for the arbitration being played: its drones so far.
//! Redrawn only when a drone spawns or despawns, a rotation ends or the
//! crowded share moves a percent, so it says when the last drone
//! came (run time, as the game's own timer counts) rather than how long
//! ago, and leaves the full list of spawn times to the app's Arbitrations tab.

use std::time::Duration;

use fluffyframe_core::config::settings::OverlayKind;
use fluffyframe_core::services::arbi_run::{ArbiRun, ArbiStep, Spawn};
use fluffyframe_core::services::ee_log_monitor::LogEvent;
use fluffyframe_core::services::item_database::ItemDb;
use fluffyframe_overlay::overlay::{Badge, Line, Panel};

use crate::components::format;
use crate::i18n::{tr, trf};
use crate::ipc::Backend;
use crate::stores::AppState;

/// Hidden after this without a drone (the log missed the run's end). Drones
/// come every ~40 s, so a quiet run this long has ended or isn't hosted.
const SHOW_FOR: Duration = Duration::from_secs(10 * 60);

/// A run's name: the game's own, else its node's.
pub fn run_name(name: Option<&str>, node: &str, db: Option<&ItemDb>) -> String {
    match name {
        // "Kala-azar (Eris) - Arbitration", as the log names it: both parts are game text.
        Some(name) => match name.split_once(" - ") {
            Some((place, mission)) => format!("{} - {}", format::node(place), crate::i18n::tr_any(mission)),
            None => format::node(name),
        },
        None => db.map_or_else(|| node.to_string(), |db| format::node(&db.node_label(node))),
    }
}

/// Shows the panel for a live run, again when its drones change, and hides
/// it when the run ends.
pub fn update(state: &mut AppState, backend: &Backend) {
    let Some(run) = state.arbi_run.as_ref().filter(|r| r.ended.is_none()) else {
        if state.arbi_overlay.take().is_some() {
            backend.overlay.hide();
        }
        return;
    };
    let panel = panel(run, state.db.as_deref());
    if state.arbi_overlay.as_ref() == Some(&panel) {
        return;
    }
    let (enabled, monitor) = {
        let s = backend.shared.settings.read().unwrap();
        (s.overlay_enabled, s.overlay_monitor.clone())
    };
    if !enabled {
        return;
    }
    backend.overlay.show_for(OverlayKind::Arbitration.id(), monitor.as_deref(), panel.clone(), SHOW_FOR);
    state.arbi_overlay = Some(panel);
}

/// A made-up run eight drones in, for placing and previewing the panel: an
/// enemy every 5 s with the AI's count, every eighth a drone.
pub fn sample() -> Panel {
    let mut run = ArbiRun::new("SolNode17".into(), Some("Kelashin (Neptune)".into()), None, 0.0);
    run.mission_start = Some(0.0);
    for i in 1..=67u32 {
        let agent = if i % 8 == 0 { "CorpusEliteShieldDroneAgent1" } else { "CorpusEliteCrewmanAgent3" };
        let line = format!("{agent} MonitoredTicking {}", 8 + i * 7 % 17);
        if let Some(spawn) = Spawn::parse(&line) {
            run.apply(&LogEvent::Arbi(f64::from(i) * 5.0, ArbiStep::Spawn(spawn)));
        }
    }
    run.despawned = 1;
    panel(&run, None)
}

fn panel(run: &ArbiRun, db: Option<&ItemDb>) -> Panel {
    let count = Badge { text: run.drones.len().to_string(), color: [74, 222, 128, 255] };
    let mut lines = vec![Line::Heading { text: tr("Drones spawned").into(), accent: true, badges: vec![count] }];
    match run.drones.last() {
        None => lines.push(tr("No drones logged yet. Only the host's log has them: as a client you won't see any.").into()),
        Some(&last) => {
            let mut parts = vec![trf("Last at {}", &[&format::clock(last)]), trf("Despawned: {}", &[&run.despawned])];
            if let Some(gap) = run.mean_interval() {
                parts.push(trf("Every ~{}", &[&format::clock(gap)]));
            }
            lines.push(parts.join(" · ").into());
            // As of the last drone or reward, so the panel still only changes with them.
            let at = run.rotations.last().map_or(last, |&r| r.max(last));
            if let Some(pace) = run.vitus_per_hour(at) {
                lines.push(trf("Vitus pace: ~{} per hour", &[&format!("{pace:.0}")]).into());
            }
        }
    }
    let mission_type = db.and_then(|db| db.regions.get(&run.node)).map_or("", |r| r.mission_type.as_str());
    if let Some((threshold, share)) = run.crowded(mission_type) {
        lines.push(trf("Saturation: {0}% of the time at {1}+ enemies", &[&format!("{:.0}", share * 100.0), &threshold]).into());
    }
    Panel { title: run_name(run.name.as_deref(), &run.node, db), lines }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preview_shows_the_vitus_pace_and_saturation() {
        let panel = sample();
        let text: Vec<&str> = panel.lines.iter().filter_map(|l| if let Line::Text(t) = l { Some(t.as_str()) } else { None }).collect();
        assert!(text.iter().any(|t| t.starts_with("Vitus pace: ~")), "{text:?}");
        assert!(text.iter().any(|t| t.starts_with("Saturation: ")), "{text:?}");
        assert!(matches!(&panel.lines[0], Line::Heading { badges, .. } if badges[0].text == "8"));
    }
}
