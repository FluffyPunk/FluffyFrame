//! The in-game panel for the Eidolon hunt being played: each Eidolon's water
//! limb, limb breaks, capshot and shrine as they happen, timed like the Runs
//! view (see `eidolon_run`). Redrawn when a step happens, hidden once the
//! hunt is back in town.

use std::time::Duration;

use fluffyframe_core::config::settings::OverlayKind;
use fluffyframe_core::services::eidolon_run::{Eidolon, EidolonKind, EidolonRecord};
use fluffyframe_overlay::overlay::{Badge, Line, Panel};

use crate::components::format::precise;
use crate::i18n::{tr, trf};
use crate::ipc::Backend;
use crate::stores::AppState;

/// Hidden after this without a step (the log missed the hunt's end). The
/// longest wait in a hunt is night falling.
const SHOW_FOR: Duration = Duration::from_secs(15 * 60);

const GOOD: [u8; 4] = [74, 222, 128, 255];
const MUTED: [u8; 4] = [148, 148, 160, 255];

pub fn kind_name(kind: EidolonKind) -> &'static str {
    match kind {
        EidolonKind::Teralyst => tr("Teralyst"),
        EidolonKind::Gantulyst => tr("Gantulyst"),
        EidolonKind::Hydrolyst => tr("Hydrolyst"),
    }
}

/// How many limbs the Eidolon has.
fn limb_count(kind: EidolonKind) -> usize {
    if kind == EidolonKind::Teralyst { 4 } else { 6 }
}

/// Shows the panel for the hunt in play, again when it changes, and hides it
/// once the hunt ended.
pub fn update(state: &mut AppState, backend: &Backend) {
    let Some(hunt) = &state.eidolon_hunt else {
        if state.eidolon_overlay.take().is_some() {
            backend.overlay.hide();
        }
        return;
    };
    let panel = panel(hunt);
    if state.eidolon_overlay.as_ref() == Some(&panel) {
        return;
    }
    let (enabled, monitor) = {
        let s = backend.shared.settings.read().unwrap();
        (s.overlay_enabled, s.overlay_monitor.clone())
    };
    if !enabled {
        return;
    }
    backend.overlay.show_for(OverlayKind::Eidolon.id(), monitor.as_deref(), panel.clone(), SHOW_FOR);
    state.eidolon_overlay = Some(panel);
}

/// A made-up Tridolon: two captured, the Hydrolyst being fought. Built from
/// the times a player would see (water limb, breaks past the lockout,
/// capshot, shrine), so the panel shows them back.
pub fn sample() -> Panel {
    use fluffyframe_core::services::eidolon_run::{CAPSHOT_LOCKOUT, LIMB_LOCKOUT};
    // `water`: spawn to the first limb; `breaks`: each later limb past the lockout.
    let eidolon = |kind, spawned: f64, water: f64, breaks: &[f64], capshot: Option<f64>, shrine: Option<f64>| {
        let mut limbs = vec![spawned + water];
        for b in breaks {
            limbs.push(limbs.last().unwrap() + LIMB_LOCKOUT + b);
        }
        let arcane = capshot.map(|c| limbs.last().unwrap() + CAPSHOT_LOCKOUT + c);
        Eidolon {
            kind,
            appeared: shrine.unwrap_or(spawned - 6.0),
            spawned,
            limbs,
            captured: arcane.map(|a| a - 4.0),
            arcane,
            shrine,
            shard: shrine.map(|s| s + 9.5),
        }
    };
    let teralyst = eidolon(EidolonKind::Teralyst, 62.0, 9.3, &[1.8, 2.4, 1.2], Some(2.6), None);
    let shrine = teralyst.arcane.unwrap() + 31.5;
    let gantulyst = eidolon(EidolonKind::Gantulyst, shrine + 14.0, 7.1, &[1.5, 3.1, 1.9, 2.2, 1.4], Some(3.4), Some(shrine));
    let shrine = gantulyst.arcane.unwrap() + 28.0;
    let hydrolyst = eidolon(EidolonKind::Hydrolyst, shrine + 14.0, 8.4, &[2.0], None, Some(shrine));
    let hunt = EidolonRecord {
        ended_at: chrono::Utc::now(),
        load: Some(0.0),
        night: Some(12.0),
        extraction: hydrolyst.limbs.last().unwrap() + 5.0,
        eidolons: vec![teralyst, gantulyst, hydrolyst],
    };
    panel(&hunt)
}

fn panel(hunt: &EidolonRecord) -> Panel {
    let mut lines = Vec::new();
    for (i, e) in hunt.eidolons.iter().enumerate() {
        if i > 0 {
            lines.push(Line::Gap);
        }
        let badge = if e.captured.is_some() {
            Badge { text: tr("Captured").into(), color: GOOD }
        } else {
            Badge { text: format!("{}/{}", e.limbs.len(), limb_count(e.kind)), color: MUTED }
        };
        let current = i + 1 == hunt.eidolons.len();
        lines.push(Line::Heading { text: kind_name(e.kind).into(), accent: current, badges: vec![badge] });

        let mut parts = Vec::new();
        if let Some((shrine, _)) = e.shrine_time(hunt.prev_arcane(i)) {
            parts.push(trf("Shrine {}", &[&precise(shrine)]));
        }
        if let Some(water) = e.water_limb() {
            parts.push(trf("Water limb {}", &[&precise(water)]));
        }
        if let Some(capshot) = e.capshot().filter(|_| e.arcane.is_some()) {
            parts.push(trf("Capshot {}", &[&precise(capshot)]));
        }
        if !parts.is_empty() {
            lines.push(parts.join(" · ").into());
        }
        let breaks: Vec<String> = e.limb_breaks().into_iter().map(precise).collect();
        if !breaks.is_empty() {
            lines.push(trf("Limbs {}", &[&breaks.join("  ")]).into());
        }
    }
    if let Some(median) = hunt.median_limb_break() {
        lines.push(Line::Gap);
        lines.push(trf("Median limb break {}", &[&precise(median)]).into());
    }
    Panel { title: tr("Eidolon hunt").into(), lines }
}
