//! The in-game panel for a riven mid-cycle: its current roll and the new one
//! on offer, shown over the game as soon as a read finds the cycle (hotkey or
//! EE.log), hidden once the roll is chosen.

use std::time::Duration;

use fluffyframe_core::config::settings::OverlayKind;
use fluffyframe_core::services::riven_good_rolls::{AttrGrade, GoodRoll, GoodRollData, Pick, sheet_tag};
use fluffyframe_core::services::rivens::{self, DecodedRiven, DecodedStat, OwnedRiven};
use fluffyframe_overlay::overlay::{Badge, Line, Panel, Rgba, StatLine};

use crate::i18n::{tr, tr_any};
use crate::ipc::Backend;
use crate::stores::AppState;

/// Hidden after this even if no choice was seen (the game closed, the log
/// missed it).
const SHOW_FOR: Duration = Duration::from_secs(5 * 60);

/// Shows the panel for a new roll on offer, or hides it once none is.
/// Called whenever the inventory changes. A roll is shown once: it stays in
/// the inventory until chosen, and later reads (every few minutes) mustn't
/// bring the panel back over the game.
pub fn update(state: &mut AppState, backend: &Backend) {
    let Some(riven) = state.inventory.as_ref().and_then(|inv| inv.rivens.iter().find(|r| r.pending.is_some()).cloned()) else {
        if state.riven_overlay.take().is_some() {
            backend.overlay.hide();
        }
        return;
    };
    let roll = serde_json::to_string(&riven).unwrap_or_default();
    if state.riven_overlay.as_ref() == Some(&roll) {
        return;
    }
    let (enabled, monitor) = {
        let s = backend.shared.settings.read().unwrap();
        (s.overlay_enabled, s.overlay_monitor.clone())
    };
    // Game data not loaded yet: shown by the next read instead.
    let Some(panel) = panel(state, &riven).filter(|_| enabled) else { return };
    backend.overlay.show_for(OverlayKind::Riven.id(), monitor.as_deref(), panel, SHOW_FOR);
    state.riven_overlay = Some(roll);
}

/// `riven`'s current roll and the one on offer, as a panel (None: the game
/// data to decode them isn't loaded yet). Styled after WFHelper's riven
/// overlay: green buff and red curse rows with grade badges, and the weapon's
/// good stats as chips.
fn panel(state: &AppState, riven: &OwnedRiven) -> Option<Panel> {
    let db = state.db.as_ref()?;
    let decode = |r: &OwnedRiven| rivens::decode(r, &db.rivens, state.good_rolls.as_deref());
    let (current, new) = (decode(riven)?, decode(riven.pending.as_deref()?)?);
    // The community sheet's row for the weapon: what it wants and tolerates.
    let sheet = state.good_rolls.as_deref().and_then(|g| g.get(&current.weapon_name, &db.rivens));
    let label = |tag: &str| db.rivens.entry(&riven.item_type, tag).map_or_else(|| tag.to_string(), |e| e.name.clone());
    Some(build(&current, &new, sheet, &label))
}

/// The panel for a decoded cycle: `sheet` is the weapon's good-roll row,
/// `label` names its stat tags.
fn build(current: &DecodedRiven, new: &DecodedRiven, sheet: Option<&GoodRollData>, label: &dyn Fn(&str) -> String) -> Panel {
    let title = format!("{} {}", tr_any(&current.weapon_name), current.suffix).trim().to_string();
    let mut lines = roll_lines(tr("Current"), false, current, sheet);
    lines.push(Line::Gap);
    lines.extend(roll_lines(tr("New roll"), true, new, sheet));
    lines.push(Line::Gap);
    // The sheet row closest to the new roll; highlighted: what the new roll has.
    match best_row(sheet, new) {
        Some(row) => {
            let has = |tag: &str, positive: bool| new.stats.iter().any(|s| s.positive == positive && sheet_tag(&s.tag) == tag);
            let chips = |tags: Vec<&str>, positive: bool, empty: &str| -> Vec<(String, bool)> {
                if tags.is_empty() {
                    return vec![(empty.to_string(), false)];
                }
                tags.into_iter().map(|t| (label(t), has(t, positive))).collect()
            };
            lines.push(Line::Chips { label: tr("Good buffs").into(), good: true, chips: chips(row.wanted(), true, tr("any")) });
            // The sheet's ANY: whatever else rolls is harmless too.
            let any = row.negatives.iter().flatten().any(|p| *p == Pick::Any);
            let mut curses = chips(row.accepted(), false, if any { tr("any") } else { tr("none") });
            if any && !row.accepted().is_empty() {
                curses.push((tr("any").to_string(), false));
            }
            lines.push(Line::Chips { label: tr("Good curses").into(), good: false, chips: curses });
        }
        None => lines.push(tr("No good-roll data for this weapon.").into()),
    }
    Panel { title, lines }
}

/// A made-up Soma Prime cycle, for placing and previewing the panel.
pub fn sample() -> Panel {
    let stat = |tag: &str, name: &str, value: f64, positive: bool, roll: f64, grade: &'static str| DecodedStat {
        tag: tag.into(),
        name: name.into(),
        value,
        multiplier: false,
        unit: "%",
        positive,
        roll,
        grade,
    };
    let riven = |suffix: &str, stats: Vec<DecodedStat>, grade: &'static str, perfect: f64, attr_grade: AttrGrade| DecodedRiven {
        weapon_name: "Soma Prime".into(),
        suffix: suffix.into(),
        disposition: 0.5,
        stats,
        grade,
        perfect,
        attr_grade: Some(attr_grade),
        endo: 0,
    };
    let current = riven(
        "Crita-satidra",
        vec![
            stat("WeaponCritChanceMod", "Critical Chance", 92.4, true, 0.62, "B+"),
            stat("WeaponFireRateMod", "Fire Rate", 41.7, true, 0.35, "C"),
            stat("WeaponZoomFovMod", "Zoom", -24.1, false, 0.70, "B-"),
        ],
        "B",
        0.55,
        AttrGrade::Ok,
    );
    let new = riven(
        "Critacron",
        vec![
            stat("WeaponCritChanceMod", "Critical Chance", 108.9, true, 0.91, "A+"),
            stat("WeaponCritDamageMod", "Critical Damage", 86.3, true, 0.78, "A"),
            stat("WeaponDamageAmountMod", "Damage", 121.5, true, 0.84, "A"),
            stat("WeaponZoomFovMod", "Zoom", -19.8, false, 0.88, "A"),
        ],
        "A",
        0.85,
        AttrGrade::Great,
    );
    let pick = |tag: &str| Pick::Stat { tag: tag.into(), only: None, stars: 0 };
    let sheet = GoodRollData {
        rolls: vec![GoodRoll {
            positives: vec![
                vec![vec![pick("WeaponCritChanceMod")]],
                vec![vec![pick("WeaponCritDamageMod")]],
                vec![vec![pick("WeaponDamageAmountMod"), pick("WeaponElectricityDamageMod")]],
            ],
            negatives: vec![vec![pick("WeaponZoomFovMod")], vec![pick("WeaponArmorPiercingDamageMod")]],
            notes: vec![],
        }],
    };
    let label = |tag: &str| {
        match tag {
            "WeaponCritChanceMod" => "Critical Chance",
            "WeaponCritDamageMod" => "Critical Damage",
            "WeaponDamageAmountMod" => "Damage",
            "WeaponElectricityDamageMod" => "Electricity",
            "WeaponZoomFovMod" => "Zoom",
            "WeaponArmorPiercingDamageMod" => "Puncture",
            other => other,
        }
        .to_string()
    };
    build(&current, &new, Some(&sheet), &label)
}

/// A roll's heading ("CURRENT · 71%" with its grade and the sheet's verdict)
/// and a row per stat: value, name (green when the weapon wants it), grade
/// and the roll's multiplier ("x1.07").
fn roll_lines(label: &str, accent: bool, d: &DecodedRiven, sheet: Option<&GoodRollData>) -> Vec<Line> {
    let mut badges = vec![Badge { text: d.grade.to_string(), color: grade_color(d.grade) }];
    if let Some(g) = d.attr_grade {
        badges.push(Badge { text: tr(g.label()).to_string(), color: attr_color(g) });
    }
    let heading = Line::Heading { text: format!("{label} · {}%", (d.perfect * 100.0).round()), accent, badges };
    let row = best_row(sheet, d);
    let good = |s: &DecodedStat| {
        let tag = sheet_tag(&s.tag);
        row.is_some_and(|row| if s.positive { row.wants(&tag) } else { row.accepts(&tag) })
    };
    let stats = d.stats.iter().map(|s| {
        Line::Stat(StatLine {
            value: s.value_text(),
            name: s.name.clone(),
            curse: !s.positive,
            dot: dot_color(s.grade),
            highlight: good(s),
            grade: Some(Badge { text: s.grade.to_string(), color: grade_color(s.grade) }),
            quality: Some(s.roll_ratio_text()),
        })
    });
    std::iter::once(heading).chain(stats).collect()
}

/// The sheet row that suits `d` best (the one its verdict comes from).
fn best_row<'a>(sheet: Option<&'a GoodRollData>, d: &DecodedRiven) -> Option<&'a GoodRoll> {
    let tags = |positive: bool| d.stats.iter().filter(|s| s.positive == positive).map(|s| s.tag.as_str()).collect::<Vec<_>>();
    sheet?.best(&tags(true), &tags(false)).map(|(row, _)| row)
}

/// Grade badge colours (WFHelper): S bright green, A green, B yellow, C
/// orange, F red.
fn grade_color(grade: &str) -> Rgba {
    match grade.chars().next() {
        Some('S') => [74, 222, 128, 255],
        Some('A') => [106, 171, 122, 255],
        Some('B') => [250, 204, 21, 255],
        Some('C') => [249, 115, 22, 255],
        _ => [239, 68, 68, 255],
    }
}

/// The quality dot's colour: finer than the badge, per grade step (WFHelper).
fn dot_color(grade: &str) -> Rgba {
    match grade {
        "S" => [212, 160, 23, 255],
        "A+" => [46, 204, 64, 255],
        "A" => [39, 174, 96, 255],
        "A-" => [30, 132, 73, 255],
        "B+" => [52, 152, 219, 255],
        "B" => [41, 128, 185, 255],
        "B-" => [36, 113, 163, 255],
        "C+" => [230, 126, 34, 255],
        "C" => [211, 84, 0, 255],
        "C-" => [160, 64, 0, 255],
        _ => [231, 76, 60, 255],
    }
}

/// The weapon sheet's verdict colours (WFHelper): Great, Good, OK, Bad.
fn attr_color(g: AttrGrade) -> Rgba {
    match g {
        AttrGrade::Great => [74, 222, 128, 255],
        AttrGrade::Good => [106, 171, 122, 255],
        AttrGrade::Ok => [250, 204, 21, 255],
        AttrGrade::Bad => [239, 68, 68, 255],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_follow_the_grade() {
        assert_eq!(grade_color("A-"), grade_color("A+"));
        assert_ne!(dot_color("A-"), dot_color("A+"));
        assert_eq!(grade_color("F"), [239, 68, 68, 255]);
    }

    #[test]
    fn sample_names_every_chip() {
        for line in sample().lines {
            if let Line::Chips { chips, .. } = line {
                assert!(chips.iter().all(|(text, _)| !text.starts_with("Weapon")), "raw tag in {chips:?}");
            }
        }
    }
}
