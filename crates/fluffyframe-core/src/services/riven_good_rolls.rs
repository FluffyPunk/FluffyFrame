//! The community riven good-rolls sheet (Megrim, Valkyrial and Lia, after 44bananas'
//! original) and the attribute grade it gives a riven (original: `services/rivenBestAttributes.ts`,
//! `config/shared/rivenGoodRolls.ts`, `gradeFromGoodRolls` in `services/rivenGrading.ts`).
//!
//! The sheet is a single tab with a row per roll worth having: three buff slots and the
//! harmless curses, each cell ranked with `>` (better first) and `/` (equally good). Rows
//! with a blank name are further rolls for the weapon above, e.g. Profit Taker rolls.

use std::collections::HashMap;
use std::time::Duration;

use super::riven_data::{RivenTables, slug};
use super::{http, json_cache};

const SHEET_ID: &str = "1OQGKpWXeoPaN0Cy7mTvVZMRcwvZXgIC3EO1AIRAkwDg";
/// The community riven good-rolls spreadsheet.
pub fn sheet_url() -> String {
    format!("https://docs.google.com/spreadsheets/d/{SHEET_ID}")
}

const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);

/// One entry of a sheet cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    /// A stat, as a gun-side tag (see [`sheet_tag`]). `only` is the sheet's condition on it:
    /// "infl" (Melee Influence builds), "inc" (incarnon form), "0%" (the weapon deals none of
    /// that damage, so the curse is harmless), a variant name. `stars` point at the row's notes.
    Stat { tag: String, only: Option<String>, stars: usize },
    /// Any stat will do.
    Any,
    /// The slot may stay empty.
    None,
}

impl Pick {
    fn fits(&self, tag: &str) -> bool {
        match self {
            Pick::Stat { tag: t, .. } => t == tag,
            Pick::Any => true,
            Pick::None => false,
        }
    }

    fn tag(&self) -> Option<&str> {
        match self {
            Pick::Stat { tag, .. } => Some(tag),
            _ => None,
        }
    }
}

/// A sheet cell: groups of equally good picks, best group first.
pub type Ranked = Vec<Vec<Pick>>;

/// One sheet row: a roll worth having.
#[derive(Debug, Clone, Default)]
pub struct GoodRoll {
    /// The three buff slots. The first two make the roll; the third is a bonus.
    pub positives: Vec<Ranked>,
    /// Curses that do no harm on this roll, least harmful first.
    pub negatives: Ranked,
    /// The row's notes: which weapon mode or activity it is for, and the footnotes of starred stats.
    pub notes: Vec<String>,
}

impl GoodRoll {
    /// Whether the roll wants `tag` (a sheet tag) as a buff.
    pub fn wants(&self, tag: &str) -> bool {
        self.positives.iter().flatten().flatten().any(|p| p.tag() == Some(tag))
    }

    /// Whether `tag` (a sheet tag) is a harmless curse on this roll.
    pub fn accepts(&self, tag: &str) -> bool {
        self.negatives.iter().flatten().any(|p| p.fits(tag))
    }

    /// Wanted buffs in sheet order (slot, then rank), without repeats.
    pub fn wanted(&self) -> Vec<&str> {
        unique(self.positives.iter().flatten().flatten())
    }

    /// Harmless curses in sheet order, without repeats.
    pub fn accepted(&self) -> Vec<&str> {
        unique(self.negatives.iter().flatten())
    }

    /// Whether every buff takes a slot of its own that lists it, and the first two
    /// slots are taken (unless the sheet allows them empty).
    fn fits(&self, buffs: &[String]) -> bool {
        fn assign(slots: &[Ranked], free: &mut [bool], buffs: &[String]) -> bool {
            let Some((buff, rest)) = buffs.split_first() else {
                let may_be_empty = |slot: &Ranked| slot.is_empty() || slot.iter().flatten().any(|p| *p == Pick::None);
                return slots.iter().zip(free.iter()).take(2).all(|(slot, &free)| !free || may_be_empty(slot));
            };
            (0..slots.len()).any(|i| {
                if !free[i] || !slots[i].iter().flatten().any(|p| p.fits(buff)) {
                    return false;
                }
                free[i] = false;
                let ok = assign(slots, free, rest);
                free[i] = true;
                ok
            })
        }
        assign(&self.positives, &mut vec![true; self.positives.len()], buffs)
    }

    /// The grade on this roll's terms, from sheet-tag buffs and curses.
    fn grade(&self, buffs: &[String], curses: &[String]) -> AttrGrade {
        // Per curse: harmless, hurts a wanted stat ("Bad"), or neither.
        let bad_curse = curses.iter().any(|c| !self.accepts(c) && self.wants(c));
        let neutral_curse = curses.iter().any(|c| !self.accepts(c) && !self.wants(c));
        let helping = buffs.iter().filter(|b| self.wants(b)).count();
        let fits = self.fits(buffs);
        if bad_curse {
            if (fits && helping >= 2) || helping >= 3 { AttrGrade::Ok } else { AttrGrade::Bad }
        } else if neutral_curse {
            if fits || helping >= 2 {
                AttrGrade::Good
            } else if helping >= 1 {
                AttrGrade::Ok
            } else {
                AttrGrade::Bad
            }
        } else if fits {
            if helping >= 2 && !curses.is_empty() { AttrGrade::Great } else { AttrGrade::Good }
        } else if helping >= 2 {
            AttrGrade::Good
        } else if helping >= 1 {
            AttrGrade::Ok
        } else {
            AttrGrade::Bad
        }
    }
}

fn unique<'a>(picks: impl Iterator<Item = &'a Pick>) -> Vec<&'a str> {
    let mut out: Vec<&str> = Vec::new();
    for tag in picks.filter_map(Pick::tag) {
        if !out.contains(&tag) {
            out.push(tag);
        }
    }
    out
}

/// A weapon's rows, most usable first (the sheet's order).
#[derive(Debug, Clone, Default)]
pub struct GoodRollData {
    pub rolls: Vec<GoodRoll>,
}

impl GoodRollData {
    /// The row that suits a riven best, with its grade; ties go to the earlier row.
    /// `buffs` and `curses` are riven tags.
    pub fn best(&self, buffs: &[&str], curses: &[&str]) -> Option<(&GoodRoll, AttrGrade)> {
        let buffs: Vec<String> = buffs.iter().map(|t| sheet_tag(t)).collect();
        let curses: Vec<String> = curses.iter().map(|t| sheet_tag(t)).collect();
        let mut best: Option<(&GoodRoll, AttrGrade)> = None;
        for roll in &self.rolls {
            let grade = roll.grade(&buffs, &curses);
            if best.is_none_or(|(_, g)| grade > g) {
                best = Some((roll, grade));
            }
        }
        best
    }
}

/// The sheet, keyed by lowercase weapon (family) name.
#[derive(Debug, Default)]
pub struct GoodRolls {
    by_name: HashMap<String, GoodRollData>,
    by_slug: HashMap<String, String>,
}

/// GOOD/BAD badge on a riven card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AttrGrade {
    Bad,
    Ok,
    Good,
    Great,
}

impl AttrGrade {
    pub const ALL: [AttrGrade; 4] = [AttrGrade::Great, AttrGrade::Good, AttrGrade::Ok, AttrGrade::Bad];

    pub fn label(self) -> &'static str {
        match self {
            AttrGrade::Great => "Great",
            AttrGrade::Good => "Good",
            AttrGrade::Ok => "OK",
            AttrGrade::Bad => "Bad",
        }
    }
}

/// The sheet's abbreviations (its legend) as gun-side tags. It names the melee
/// stats that share a slot with a gun stat (DMG, EFF, faction damage) alike.
fn tags_for(abbrev: &str) -> &'static [&'static str] {
    match abbrev {
        "MS" => &["WeaponFireIterationsMod"],
        "DMG" => &["WeaponDamageAmountMod"],
        "CC" => &["WeaponCritChanceMod"],
        "CD" => &["WeaponCritDamageMod"],
        "WPC" => &["WeaponWeakpointCriticalChance"],
        "WPD" => &["WeaponWeakpointDamage"],
        "SDMG" => &["WeaponStatusDamage"],
        "SC" => &["WeaponStunChanceMod"],
        "SD" => &["WeaponProcTimeMod"],
        "FR" | "AS" => &["WeaponFireRateMod"],
        "RNG" | "RANGE" => &["WeaponMeleeRangeIncMod"],
        "PT" => &["WeaponPunctureDepthMod"],
        "RLS" => &["WeaponReloadSpeedMod"],
        "EFF" => &["WeaponAmmoEfficiency"],
        "HDMG" => &["WeaponMeleeHeavyAttackDamageMod"],
        "WUP" => &["WeaponMeleeHeavyAttackChargeMod"],
        "SLAM" => &["WeaponMeleeSlamDamageMod"],
        "IC" => &["WeaponMeleeComboInitialBonusMod"],
        "CCC" => &["WeaponMeleeComboBonusOnHitMod"],
        "FIN" => &["WeaponMeleeFinisherDamageMod"],
        "SLIDE" => &["SlideAttackCritChanceMod"],
        "PARRY" => &["WeaponMeleeParryAngleMod"],
        "HEAT" => &["WeaponFireDamageMod"],
        "COLD" => &["WeaponFreezeDamageMod"],
        "ELEC" => &["WeaponElectricityDamageMod"],
        "TOX" => &["WeaponToxinDamageMod"],
        "BLAST" => &["WeaponBlastDamageMod"],
        "COR" => &["WeaponCorrosiveDamageMod"],
        "GAS" => &["WeaponGasDamageMod"],
        "MAGNETIC" => &["WeaponMagneticDamageMod"],
        "RAD" => &["WeaponRadiationDamageMod"],
        "VIR" | "VIRAL" => &["WeaponViralDamageMod"],
        "IMP" => &["WeaponImpactDamageMod"],
        "PUNC" => &["WeaponArmorPiercingDamageMod"],
        "SL" | "SLASH" => &["WeaponSlashDamageMod"],
        "MC" | "MAG" => &["WeaponClipMaxMod"],
        "AMMO" => &["WeaponAmmoMaxMod"],
        "PFS" => &["WeaponProjectileSpeedMod"],
        "REC" | "RECOIL" => &["WeaponRecoilReductionMod"],
        "Z" | "ZOOM" => &["WeaponZoomFovMod"],
        "DTG" => &["WeaponFactionDamageGrineer"],
        "DTC" => &["WeaponFactionDamageCorpus"],
        "DTI" => &["WeaponFactionDamageInfested"],
        "BANE" => &[
            "WeaponFactionDamageGrineer",
            "WeaponFactionDamageCorpus",
            "WeaponFactionDamageInfested",
            "WeaponFactionDamageOrokin",
            "WeaponFactionDamageScaldra",
            "WeaponFactionDamageTechrot",
        ],
        _ => &[],
    }
}

/// A riven tag as the sheet names it: melee damage, heavy attack efficiency and
/// melee faction damage share their gun stat's abbreviation.
pub fn sheet_tag(tag: &str) -> String {
    match tag {
        "WeaponMeleeDamageMod" => "WeaponDamageAmountMod".into(),
        "WeaponMeleeComboEfficiencyMod" => "WeaponAmmoEfficiency".into(),
        _ => tag.replace("WeaponMeleeFaction", "WeaponFaction"),
    }
}

fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = vec![vec![]];
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    field.push('"');
                    chars.next();
                }
                '"' => quoted = false,
                _ => field.push(c),
            }
        } else {
            match c {
                '"' => quoted = true,
                ',' => rows.last_mut().unwrap().push(std::mem::take(&mut field)),
                '\n' => {
                    rows.last_mut().unwrap().push(std::mem::take(&mut field));
                    rows.push(vec![]);
                }
                '\r' => {}
                _ => field.push(c),
            }
        }
    }
    if !field.is_empty() || !rows.last().unwrap().is_empty() {
        rows.last_mut().unwrap().push(field);
    }
    rows.retain(|r| r.len() > 1 || r.first().is_some_and(|f| !f.is_empty()));
    rows
}

/// Splits on `sep` outside parentheses ("ANY (not AS/CCC)" stays whole).
fn split_top(s: &str, sep: char) -> Vec<&str> {
    let (mut out, mut depth, mut start) = (Vec::new(), 0i32, 0);
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            c if c == sep && depth <= 0 => {
                out.push(&s[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

/// "ELEC(infl)*" → Electricity, only for Melee Influence, first footnote.
/// Unknown abbreviations give nothing; a missing separator ("IMP Z") reads as "/".
fn parse_pick(text: &str) -> Vec<Pick> {
    let stars = text.matches('*').count();
    let text = text.replace('*', "");
    let (head, only) = match text.split_once('(') {
        Some((head, rest)) => (head, Some(rest.trim().trim_end_matches(')').trim().to_string()).filter(|o| !o.is_empty())),
        None => (text.as_str(), None),
    };
    match head.trim().to_uppercase().as_str() {
        "ANY" => vec![Pick::Any],
        "NONE" => vec![Pick::None],
        abbrev if abbrev.contains(char::is_whitespace) && only.is_none() => abbrev.split_whitespace().flat_map(parse_pick).collect(),
        abbrev => tags_for(abbrev).iter().map(|t| Pick::Stat { tag: t.to_string(), only: only.clone(), stars }).collect(),
    }
}

/// "CC / COR > FR / DMG*" → `[[CC, COR], [FR, DMG]]`.
fn parse_cell(cell: &str) -> Ranked {
    split_top(cell, '>')
        .into_iter()
        .map(|group| split_top(group, '/').into_iter().flat_map(parse_pick).collect::<Vec<_>>())
        .filter(|group| !group.is_empty())
        .collect()
}

/// The weapon rows under the "Name | Positives | … | Negatives | … | Notes" header.
fn parse_sheet(csv: &str) -> crate::Result<Vec<(String, GoodRoll)>> {
    let rows = parse_csv(csv.trim_start_matches('\u{feff}'));
    fn cell(row: &[String], i: usize) -> &str {
        row.get(i).map(String::as_str).unwrap_or("")
    }
    let Some(header_at) = rows.iter().position(|r| cell(r, 0).trim().eq_ignore_ascii_case("name")) else {
        anyhow::bail!("good-rolls sheet has no Name header");
    };
    let header: Vec<String> = rows[header_at].iter().map(|h| h.trim().to_lowercase()).collect();
    let col = |p: &str| header.iter().position(|h| h.starts_with(p));
    let (Some(pos), Some(neg)) = (col("positive"), col("negative")) else {
        anyhow::bail!("unexpected good-rolls header: {header:?}");
    };
    let notes = col("notes");
    let mut out: Vec<(String, GoodRoll)> = Vec::new();
    for row in &rows[header_at + 1..] {
        let positives: Vec<Ranked> = (pos..pos + 3).map(|i| parse_cell(cell(row, i))).collect();
        let mut negatives = parse_cell(cell(row, neg));
        let note = notes.map(|i| cell(row, i).trim()).filter(|n| !n.is_empty()).map(str::to_string);
        // A row with only a note carries on the notes of the row above.
        if positives.iter().all(Vec::is_empty) && negatives.is_empty() {
            if let (Some(note), Some((_, last))) = (note, out.last_mut()) {
                last.notes.push(note);
            }
            continue;
        }
        let name_cell = cell(row, 0).trim();
        let (name, mode) = if name_cell.is_empty() {
            // Another roll for the weapon above; a blank negatives cell is merged with its.
            let Some((name, above)) = out.last() else { continue };
            if negatives.is_empty() {
                negatives = above.negatives.clone();
            }
            (name.clone(), None)
        } else {
            // "[Vinquibus] (Melee)": the weapon, and which of its modes the row is for.
            let bare = name_cell.trim_start_matches('[');
            let (name, rest) = bare.split_once(']').unwrap_or((bare, ""));
            let mode = rest.trim().trim_start_matches('(').trim_end_matches(')').trim();
            (name.trim().to_lowercase(), Some(mode.to_string()).filter(|m| !m.is_empty()))
        };
        let notes = mode.into_iter().chain(note).collect();
        out.push((name, GoodRoll { positives, negatives, notes }));
    }
    Ok(out)
}

/// Affixes the sheet folds into the base row (warframe.market lists them apart).
const SHEET_ONLY_PREFIXES: [&str; 6] = ["coda ", "dex ", "mara ", "carmine ", "ceti ", "prime "];

impl GoodRolls {
    /// Downloads the sheet (cached a week; a stale copy beats nothing).
    pub fn load() -> crate::Result<Self> {
        let url = format!("{}/export?format=csv&gid=0", sheet_url());
        let csv = json_cache::fetch_cached("riven-good-rolls.csv", MAX_AGE, || http::get_text(&url))?;
        let mut by_name: HashMap<String, GoodRollData> = HashMap::new();
        for (name, roll) in parse_sheet(&csv)? {
            by_name.entry(name).or_default().rolls.push(roll);
        }
        let by_slug = by_name.keys().map(|k| (slug(&k.replace('&', " and ")), k.clone())).collect();
        Ok(GoodRolls { by_name, by_slug })
    }

    /// The sheet row for a weapon: exact name, then without a sheet-only prefix,
    /// then by riven family (variants share their base weapon's row).
    pub fn get(&self, weapon_name: &str, tables: &RivenTables) -> Option<&GoodRollData> {
        let lc = weapon_name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        if let Some(d) = self.by_name.get(&lc) {
            return Some(d);
        }
        let folded = SHEET_ONLY_PREFIXES.iter().find_map(|p| lc.strip_prefix(p)).unwrap_or(&lc).trim();
        if let Some(d) = self.by_name.get(folded) {
            return Some(d);
        }
        let key = self.by_slug.get(&tables.family_slug(folded))?;
        self.by_name.get(key)
    }

    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
}

/// Overall attribute grade from the buffs and curses a riven rolled: the best
/// any of the weapon's rows gives it.
pub fn grade(data: &GoodRollData, buffs: &[&str], curses: &[&str]) -> AttrGrade {
    data.best(buffs, curses).map_or(AttrGrade::Bad, |(_, g)| g)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str = "ABBREVIATIONS,,,,,,,,\n\
        Name,Positives (P),,,,,Negatives,,NOTES\n\
        ,,,,,,,,\n\
        [Rubico],MS,CD,CC > DMG / FR,,,Z > REC,,\n\
        ,CC,CD,NONE,,,,,Crit rolls\n\
        ,,,,,,,,* and its footnote\n\
        [Nikana],CC,CD,DMG / ELEC(infl)*,,,SLIDE / FIN / EFF,,\n\
        [Vinquibus] (Melee),CC,CD,ANY (not AS/CCC),,,IMP(0%) > ANY,,\n\
        [Zymos],MS,CD,COR,,,IMP Z > REC,,\n";

    fn stat(tag: &str) -> Pick {
        Pick::Stat { tag: tag.into(), only: None, stars: 0 }
    }

    #[test]
    fn parses_sheet_rows() {
        let rows = parse_sheet(CSV).unwrap();
        assert_eq!(rows.len(), 5);
        let (name, rubico) = &rows[0];
        assert_eq!(name, "rubico");
        assert_eq!(rubico.positives[0], vec![vec![stat("WeaponFireIterationsMod")]]);
        assert_eq!(
            rubico.positives[2],
            vec![vec![stat("WeaponCritChanceMod")], vec![stat("WeaponDamageAmountMod"), stat("WeaponFireRateMod")]]
        );
        assert_eq!(rubico.negatives, vec![vec![stat("WeaponZoomFovMod")], vec![stat("WeaponRecoilReductionMod")]]);

        let (name, crit) = &rows[1];
        assert_eq!(name, "rubico", "a blank name continues the weapon above");
        assert_eq!(crit.negatives, rubico.negatives, "merged negatives cell");
        assert_eq!(crit.positives[2], vec![vec![Pick::None]]);
        assert_eq!(crit.notes, vec!["Crit rolls", "* and its footnote"]);

        let nikana = &rows[2].1;
        assert_eq!(nikana.positives[2][0][1], Pick::Stat { tag: "WeaponElectricityDamageMod".into(), only: Some("infl".into()), stars: 1 });
        assert!(nikana.accepts("WeaponAmmoEfficiency"));

        let (name, vinquibus) = &rows[3];
        assert_eq!(name, "vinquibus");
        assert_eq!(vinquibus.notes, vec!["Melee"]);
        assert_eq!(vinquibus.positives[2], vec![vec![Pick::Any]], "a slash inside parentheses doesn't split");
        assert_eq!(vinquibus.negatives[0][0], Pick::Stat { tag: "WeaponImpactDamageMod".into(), only: Some("0%".into()), stars: 0 });
        assert_eq!(rows[4].1.negatives[0], vec![stat("WeaponImpactDamageMod"), stat("WeaponZoomFovMod")], "typo: no separator");
    }

    #[test]
    fn grades_on_the_best_row() {
        let mut by_name: HashMap<String, GoodRollData> = HashMap::new();
        for (name, roll) in parse_sheet(CSV).unwrap() {
            by_name.entry(name).or_default().rolls.push(roll);
        }
        let (cc, cd, ms, dmg, zoom, slash) = (
            "WeaponCritChanceMod",
            "WeaponCritDamageMod",
            "WeaponFireIterationsMod",
            "WeaponDamageAmountMod",
            "WeaponZoomFovMod",
            "WeaponSlashDamageMod",
        );
        let g = |b: &[&str], c: &[&str]| grade(&by_name["rubico"], b, c);
        assert_eq!(g(&[ms, cd, cc], &[zoom]), AttrGrade::Great);
        assert_eq!(g(&[ms, cc, cd], &[zoom]), AttrGrade::Great, "CC takes the third slot, CD the second");
        assert_eq!(g(&[ms, cd], &[]), AttrGrade::Good);
        assert_eq!(g(&[cc, cd], &[]), AttrGrade::Good, "the crit row");
        assert_eq!(g(&[ms, cd], &[cc]), AttrGrade::Ok, "curse on a wanted stat");
        assert_eq!(g(&[ms, dmg, cc], &[zoom]), AttrGrade::Good, "no CD: the second slot is empty");
        assert_eq!(g(&[slash], &[]), AttrGrade::Bad);
        assert_eq!(g(&[ms, slash], &[slash]), AttrGrade::Ok);

        let melee = |b: &[&str], c: &[&str]| grade(&by_name["nikana"], b, c);
        assert_eq!(melee(&[cc, cd, "WeaponMeleeDamageMod"], &["WeaponMeleeComboEfficiencyMod"]), AttrGrade::Great);
        let vinquibus = |b: &[&str], c: &[&str]| grade(&by_name["vinquibus"], b, c);
        assert_eq!(vinquibus(&[cc, cd, slash], &[zoom]), AttrGrade::Great, "ANY fits any third buff and any curse");
    }
}
