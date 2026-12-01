//! The in-game panel for the Eidolon hunt being played: each Eidolon's water
//! limb, limb breaks, capshot and shrine as they happen, timed like the Runs
//! view (see `eidolon_run`). Redrawn when a step happens, hidden once the
//! hunt is back in town.

use std::time::Duration;

use fluffyframe_core::config::settings::OverlayKind;
use fluffyframe_core::services::eidolon_run::{EidolonKind, EidolonRecord};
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
