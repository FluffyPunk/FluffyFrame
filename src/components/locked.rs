//! Covers for features the account hasn't unlocked yet (`services::unlocks`),
//! drawn in place of their content while Settings hides spoilers. New in this
//! port. The cover names what's missing, so it says how to get there too.

use egui::{RichText, Ui};
use fluffyframe_core::config::game_tables;
use fluffyframe_core::services::unlocks::{self, Feature, Requirement};

use crate::i18n::{tr, tr_any, trf};
use crate::stores::AppState;
use crate::theme::{self, *};

/// A requirement as the cover shows it ("Complete The War Within").
pub fn requirement_text(r: &Requirement) -> String {
    match *r {
        Requirement::Quest(q) => trf("Complete {}", &[&tr_any(q.name)]),
        Requirement::MasteryRank(rank) => trf("Reach Mastery Rank {}", &[&rank]),
        Requirement::SyndicateRank { tag, rank } => trf("Reach rank {} with {}", &[&rank, &tr_any(&game_tables::syndicate_label(tag))]),
        Requirement::Junction { planet, .. } => trf("Complete the {} Junction", &[&tr_any(planet)]),
        Requirement::StarChart => trf("Complete the star chart up to {}", &[&tr_any(unlocks::THE_NEW_WAR.name)]),
    }
}

/// The cover: a lock, "Not unlocked yet" and what it still takes.
pub fn cover(ui: &mut Ui, missing: &[Requirement]) {
    ui.add_space(6.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(format!("🔒 {}", tr("Not unlocked yet"))).size(14.0).family(theme::body_strong()).color(TEXT_SECONDARY()));
        for r in missing {
            ui.label(RichText::new(requirement_text(r)).size(12.5).color(TEXT_MUTED()));
        }
    });
    ui.add_space(6.0);
}

/// Draws `add`, or the cover while `feature` is locked.
pub fn gate(ui: &mut Ui, state: &AppState, feature: Feature, add: impl FnOnce(&mut Ui)) {
    match state.locked(feature) {
        Some(missing) => cover(ui, &missing),
        None => add(ui),
    }
}
