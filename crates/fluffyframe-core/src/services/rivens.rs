//! Owned rivens from inventory fingerprints (original: `services/rivenFingerprint.ts`,
//! `services/rivenData.ts`). The OCR riven scanner is intentionally not ported.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::game_tables;

/// Fingerprint values are fractions of this maximum.
const FINGERPRINT_MAX: f64 = 1_073_741_823.0; // 0x3FFFFFFF

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RivenStat {
    pub tag: String,
    /// 0..1 position inside the stat's roll range.
    pub roll: f64,
}

impl RivenStat {
    pub fn label(&self, melee: bool) -> String {
        game_tables::riven_stat_label(&self.tag, melee)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OwnedRiven {
    pub item_id: Option<String>,
    pub item_type: String,
    pub riven_type: String,
    /// Weapon unique name the riven is locked to.
    pub weapon: Option<String>,
    pub mastery_req: u32,
    pub rank: u32,
    pub rerolls: u32,
    pub polarity: Option<String>,
    pub buffs: Vec<RivenStat>,
    pub curses: Vec<RivenStat>,
    /// Veiled rivens carry their unlock challenge instead of stats.
    pub challenge: Option<RivenChallenge>,
    /// The roll a cycle offered, until it is kept or rejected in game
    /// (`PendingRerollFingerprint`): the reroll screen's new card.
    #[serde(default)]
    pub pending: Option<Box<OwnedRiven>>,
}

/// A veiled riven's unlock challenge (original: `describeChallengeType`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RivenChallenge {
    /// "Kill 25 Enemies with Headshots without taking damage"
    pub description: String,
    /// The description without its count or complication, for grouping.
    pub group: String,
    pub progress: Option<u32>,
    pub required: Option<u32>,
}

impl OwnedRiven {
    pub fn is_melee(&self) -> bool {
        self.riven_type == "Melee" || self.riven_type == "Zaw"
    }

    pub fn is_veiled(&self) -> bool {
        self.challenge.is_some() || self.weapon.is_none()
    }
}

const CHALLENGES: [(&str, &str); 33] = [
    ("RandomizedKill", "Kill {n} Enemies"),
    ("RandomizedKillPassengers", "Kill {n} Enemies that are on a Dropship"),
    ("RandomizedKillFallingPilots", "Kill {n} Enemies with Headshots"),
    ("RandomizedFinisherKill", "Kill {n} Enemies with Finishers"),
    ("RandomizedHeadshot", "Kill {n} Enemies with Headshots"),
    ("RandomizedHeadshotGlide", "Get {n} Headshot kills in a single Aim Glide"),
    ("RandomizedStyleKill", "Kill {n} Enemies while Sliding"),
    ("RandomizedWallClingKillstreak", "Get {n} kills in a row while Wall Dashing or Wall Latching without touching the floor"),
    ("RandomizedHeadshotUnawareBallistas", "Kill {n} unalerted Tusk Ballistas with a Headshot"),
    ("RandomizedKillSentients", "Get the killing blow on {n} Sentients"),
    ("RandomizedLongRangeSniper", "Kill {n} Enemies with Headshots from at least 75m away"),
    ("RandomizedSkiffArcher", "Destroy {n} Dargyns in flight using a bow"),
    ("RandomizedAntiAntiAir", "Destroy {n} Vruush Turrets while in Archwing without dying or becoming downed"),
    ("RandomizedFlyingHeadshotSeries", "Land {n} consecutive headshots while in Archwing in the Plains of Eidolon"),
    ("RandomizedFindCaches", "Find {n} Caches"),
    ("RandomizedFindRareMedallions", "Pick up {n} Syndicate Medallions"),
    ("RandomizedFisherman", "Catch {n} fish without missing a throw"),
    ("SustainMeleeComboThree", "Sustain a 6x Melee Combo Multiplier for 30s"),
    ("HighSurvivalPacifist", "Complete a Survival mission with level 30 or higher enemies without killing anyone"),
    ("HighExterminationUndetected", "Complete an Extermination mission with level 30 or higher enemies without being detected"),
    ("HighPerfectDefense", "Complete a Defense mission with level 30 or higher enemies with the defense objective taking no damage"),
    ("HighSoloInterceptionHobbled", "Complete a Solo Interception mission with level 30 or higher enemies and a Hobbled Dragon Key equipped"),
    ("LimitedSynthesis", "Synthesize a Simaris target without using Traps or Abilities while having a Hobbled Dragon Key equipped"),
    ("PlainsTimedVariety", "Catch one fish, mine one gem or metal, and kill one enemy in 30 seconds"),
    ("KahlMissions", "Complete {n} Kahl missions"),
    ("DJRandomizedKill", "Kill {n} Enemies"),
    ("DJRandomizedFinisherKill", "Kill {n} Enemies with Finishers"),
    ("DJRandomizedHeadshot", "Kill {n} Enemies with Headshots"),
    ("DJRandomizedStyleKill", "Kill {n} Enemies while Sliding"),
    ("DJRandomizedWallClingKillstreak", "Get {n} kills in a row while Wall Dashing or Wall Latching without touching the floor"),
    ("DJRandomizedKillPassengers", "Kill {n} Enemies that are on a Dropship"),
    ("DJRandomizedHeadshotUnawareBallistas", "Kill {n} unalerted Tusk Ballistas with a Headshot"),
    ("DJRandomizedFindCaches", "Find {n} Caches"),
];

const COMPLICATIONS: [(&str, &str); 25] = [
    ("ResetOnDamageTaken", "without taking damage"),
    ("ResetOnDowned", "without dying or becoming downed"),
    ("ResetOnMissionFailure", "without failing a mission"),
    ("ResetOnAlarmRaised", "without raising any alarms"),
    ("ResetOnAllyDowned", "without an ally becoming downed"),
    ("ResetOnDisrupt", "without being disrupted by a Magnetic Status Effect"),
    ("ResetOnGearAirSupport", "without using air support"),
    ("ResetOnGearAmmoRestores", "without using ammo consumables"),
    ("ResetOnGearCipher", "without using ciphers"),
    ("ResetOnGearEnergyRestores", "without using energy consumables"),
    ("ResetOnGearHealthRestores", "without using health consumables"),
    ("ResetOnGearShieldRestores", "without using shield-restoring consumables"),
    ("ResetOnProc", "without getting afflicted by a Status Effect"),
    ("ResetOnNewDay", "in one day"),
    ("EquippedDamageDebuffKey", "with an Extinguished Dragon Key equipped"),
    ("EquippedHealthDebuffKey", "with a Bleeding Dragon Key equipped"),
    ("EquippedShieldDebuffKey", "with a Decaying Dragon Key equipped"),
    ("EquippedSpeedDebuffKey", "with a Hobbled Dragon Key equipped"),
    ("SoloPlayer", ", while alone or in Solo Mode"),
    ("PetPresent", "with an active pet present"),
    ("SentinelPresent", "with an active sentinel present"),
    ("Invisible", "while invisible"),
    ("AimGliding", "during Aim Glide"),
    ("Sliding", "while sliding"),
    ("Undetected", "while undetected"),
];

fn leaf(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// "RandomizedFooBar" → "Randomized Foo Bar" for challenges the table lacks.
fn split_camel(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

fn parse_challenge(ch: &Value) -> RivenChallenge {
    let progress = ch.get("Progress").and_then(Value::as_u64).map(|v| v as u32);
    let required = ch.get("Required").and_then(Value::as_u64).map(|v| v as u32);
    let kind = ch.get("Type").and_then(Value::as_str).map(leaf).unwrap_or("");
    let template = CHALLENGES.iter().find(|(k, _)| *k == kind).map(|(_, t)| *t);
    let n = required.map(|r| r.to_string()).unwrap_or_else(|| "?".into());
    let mut description = match template {
        Some(t) => t.replace("{n}", &n),
        None => split_camel(kind),
    };
    if let Some(text) = ch
        .get("Complication")
        .and_then(Value::as_str)
        .and_then(|c| COMPLICATIONS.iter().find(|(k, _)| *k == leaf(c)))
        .map(|(_, t)| *t)
    {
        description = format!("{description} {text}");
    }
    let group = match template {
        Some(t) => t.replace(" {n}", "").replace("{n} ", "").trim().to_string(),
        None => split_camel(kind),
    };
    RivenChallenge { description, group, progress, required }
}

/// Unveiled rivens live in `Upgrades` under `/Upgrades/Mods/Randomized/`.
pub fn is_riven_type(item_type: &str) -> bool {
    item_type.contains("/Upgrades/Mods/Randomized/")
        && !item_type.rsplit('/').next().unwrap_or("").starts_with("Raw")
}

pub fn riven_type_label(item_type: &str) -> &'static str {
    let tail = item_type.rsplit('/').next().unwrap_or("");
    match () {
        _ if tail.contains("ModularPistol") => "Kitgun",
        _ if tail.contains("ModularMelee") => "Zaw",
        _ if tail.contains("Rifle") => "Rifle",
        _ if tail.contains("Shotgun") => "Shotgun",
        _ if tail.contains("Pistol") => "Pistol",
        _ if tail.contains("Melee") => "Melee",
        _ if tail.contains("Archgun") || tail.contains("SpaceGun") => "Archgun",
        _ if tail.contains("Pet") || tail.contains("Sentinel") => "Companion",
        _ => "Riven",
    }
}

fn stats(list: Option<&Value>) -> Vec<RivenStat> {
    list.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|b| {
                    Some(RivenStat {
                        tag: b.get("Tag")?.as_str()?.to_string(),
                        roll: (b.get("Value")?.as_f64()? / FINGERPRINT_MAX).clamp(0.0, 1.0),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A fingerprint field: a JSON string (or, in some exports, the object itself).
fn fingerprint(entry: &Value, key: &str) -> Option<Value> {
    match entry.get(key)? {
        Value::String(s) => serde_json::from_str(s).ok(),
        other => Some(other.clone()),
    }
}

pub fn parse_owned(entry: &Value) -> Option<OwnedRiven> {
    let item_type = entry.get("ItemType")?.as_str()?.to_string();
    let mut riven = from_fingerprint(entry, item_type, &fingerprint(entry, "UpgradeFingerprint")?);
    riven.pending = fingerprint(entry, "PendingRerollFingerprint")
        .filter(Value::is_object)
        .map(|fp| Box::new(from_fingerprint(entry, riven.item_type.clone(), &fp)));
    Some(riven)
}

/// The weapon a fingerprint's `compat` names. A few rivens are locked to the weapon's
/// internal base class rather than the weapon itself (Hek: `.../QuadShotgunBase`, Dark
/// Dagger: `.../DarkDaggerBase`), which is in no weapon export or market catalog; the
/// weapon is that path without "Base". No real weapon's path ends in "Base", and of all
/// riven compats (export-plus `riven_unrollables`) only these two miss the weapon export.
fn compat_weapon(compat: &str) -> String {
    compat.strip_suffix("Base").unwrap_or(compat).to_string()
}

fn from_fingerprint(entry: &Value, item_type: String, fp: &Value) -> OwnedRiven {
    let u = |k: &str| fp.get(k).and_then(Value::as_u64).unwrap_or(0) as u32;
    OwnedRiven {
        item_id: entry.get("ItemId").and_then(|v| v.get("$oid")).and_then(Value::as_str).map(str::to_string),
        riven_type: riven_type_label(&item_type).to_string(),
        weapon: fp.get("compat").and_then(Value::as_str).map(compat_weapon),
        mastery_req: u("lvlReq"),
        rank: u("lvl"),
        rerolls: u("rerolls"),
        polarity: fp.get("pol").and_then(Value::as_str).map(str::to_string),
        buffs: stats(fp.get("buffs")),
        curses: stats(fp.get("curses")),
        challenge: fp.get("challenge").filter(|c| c.is_object()).map(parse_challenge),
        pending: None,
        item_type,
    }
}

// Stat math (original: `services/rivenFingerprint.ts`, `rivenConstants.ts`,
// from browse.wf's RivenParser).
const NUM_BUFFS_ATTEN: [f64; 6] = [0.0, 1.0, 0.66000003, 0.5, 0.40000001, 0.34999999];
const NUM_BUFFS_CURSE_ATTEN: [f64; 6] = [0.0, 1.0, 0.33000001, 0.5, 1.25, 1.5];
const SPECIFIC_FIT_ATTEN: f64 = 1.5;
const BASE_DRAIN: f64 = 10.0;
pub const MAX_RANK: u32 = 8;

/// One stat as the card prints it.
#[derive(Debug, Clone)]
pub struct DecodedStat {
    pub tag: String,
    pub name: String,
    /// Card value: a percentage or plain number, or a factor for multipliers.
    pub value: f64,
    /// Printed as "x1.08" (faction damage).
    pub multiplier: bool,
    /// "%", "s" or "".
    pub unit: &'static str,
    pub positive: bool,
    /// 0..1 inside the stat's roll range (curses: lower is better).
    pub roll: f64,
    pub grade: &'static str,
}

impl DecodedStat {
    /// "+184.8%", "-10%", "x1.08", "+3.7".
    pub fn value_text(&self) -> String {
        card_text(self.value, self.multiplier, self.unit)
    }

    /// The roll as a multiplier on the stat's base value: rolls span 0.9x to 1.1x.
    pub fn roll_ratio(&self) -> f64 {
        0.9 + 0.2 * self.roll.clamp(0.0, 1.0)
    }

    /// [`Self::roll_ratio`] as the game community writes it: "x1.04".
    pub fn roll_ratio_text(&self) -> String {
        format!("x{:.2}", self.roll_ratio())
    }
}

/// A card value as printed: "+184.8%", "-10%", "x1.08", "+3.7".
fn card_text(value: f64, multiplier: bool, unit: &str) -> String {
    if multiplier {
        return format!("x{}", trim_float(value));
    }
    let sign = if value >= 0.0 { "+" } else { "" };
    format!("{sign}{}{unit}", trim_float(value))
}

/// Keep the listed value as entered, but compare at the owned card's rank.
/// The optional pair contains the owned value and the listing's rank scale.
pub fn listing_stat_text(name: &str, value: f64, unit: &str, multiplier: bool, reference: Option<(f64, f64)>) -> String {
    let mut text = format!("{} {name}", card_text(value, multiplier, unit));
    if let Some((mine, scale)) = reference {
        let baseline = if multiplier { 1.0 } else { 0.0 };
        let scaled = baseline + (value - baseline) * scale;
        let scaled = if scale != 1.0 && unit == "%" { (scaled * 10.0).round() / 10.0 } else { scaled };
        let delta = (scaled * 100.0).round() - (mine * 100.0).round();
        let delta = if delta == 0.0 { 0.0 } else { delta / 100.0 };
        let sign = if delta > 0.0 { "+" } else { "" };
        let suffix = if multiplier { "x" } else { unit };
        text.push_str(&format!(" [{sign}{}{suffix}]", trim_float(delta)));
    }
    text
}

fn trim_float(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// An unveiled riven with real card values and grades.
#[derive(Debug, Clone)]
pub struct DecodedRiven {
    pub weapon_name: String,
    /// Generated name syllables ("Visi-cronicron").
    pub suffix: String,
    pub disposition: f64,
    pub stats: Vec<DecodedStat>,
    /// Letter grade of the average buff roll (S, A+ … C-, F).
    pub grade: &'static str,
    /// Average buff roll quality 0..1: "N% perfect".
    pub perfect: f64,
    /// Against the community good-rolls sheet; None when the weapon has no row.
    pub attr_grade: Option<super::riven_good_rolls::AttrGrade>,
    /// Endo it dissolves for.
    pub endo: u32,
}

impl DecodedRiven {
    /// Endo worth showing: weak attributes plus enough rerolls or rank to matter
    /// (original: `rivenDissolveHint`).
    pub fn dissolve_hint(&self, riven: &OwnedRiven) -> Option<u32> {
        use super::riven_good_rolls::AttrGrade;
        matches!(self.attr_grade, Some(AttrGrade::Bad | AttrGrade::Ok))
            .then_some(self.endo)
            .filter(|e| riven.rerolls >= 5 || *e >= 3000)
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum GradeComparison {
    /// Compare each shared buff independently.
    #[default]
    MeanAbsolute,
    /// Compare average rolls, allowing differences to cancel out.
    AverageGrade,
}

/// Whole percentages can be rounded twice: to a tenth on the card, then
/// to an integer by the seller. Other values get only the usual 0.1 margin.
fn listing_roll(value: f64, low: f64, high: f64, percent: bool) -> Option<f64> {
    let tolerance = if percent && value.fract() == 0.0 { 0.55 } else { 0.1 };
    // Card values have at most two decimals. Absorb floating-point error at the boundary.
    let margin = tolerance + 1e-9;
    if low == high || !(low.min(high) - margin..=low.max(high) + margin).contains(&value) {
        return None;
    }
    Some(((value - low) / (high - low)).clamp(0.0, 1.0))
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ListingComparison {
    pub grade_difference: Option<f64>,
    /// Scale to the owned rank only for listings with the same buff and curse counts.
    pub difference_scale: Option<f64>,
}

/// Compare rolls across shared buffs. WFM reports rounded card
/// values, so reconstruct each roll using the listing's own rank and setup.
/// A curse affects the buff range, but its roll never affects this average.
pub fn compare_listing(
    owned: &OwnedRiven,
    disposition: f64,
    tables: &super::riven_data::RivenTables,
    listing: &super::wfm_riven_search::RivenAuction,
    mode: GradeComparison,
) -> ListingComparison {
    let buffs = listing.attributes.iter().filter(|(_, _, positive)| *positive).count();
    let curses = listing.attributes.len() - buffs;
    if !(2..=3).contains(&buffs) || curses > 1 || listing.mod_rank > MAX_RANK {
        return ListingComparison::default();
    }
    let compare = |rank| {
        let cx = StatContext { positive: true, buffs, curses, rank, disposition };
        let mut delta = 0.0;
        let mut count = 0;
        for stat in &owned.buffs {
            let Some(name) = super::wfm_riven_search::wfm_attribute(&stat.tag) else { continue };
            let Some((_, value, _)) = listing.attributes.iter().find(|(n, _, positive)| *positive && n == name) else { continue };
            let Some(entry) = tables.entry(&owned.item_type, &stat.tag) else { continue };
            let low = card_value(Some(entry), &stat.tag, 0.0, cx);
            let high = card_value(Some(entry), &stat.tag, 1.0, cx);
            let percent = entry.unit == "%" && !is_multiplier(&stat.tag);
            let Some(roll) = listing_roll(*value, low, high, percent) else { continue };
            let difference = stat.roll - roll;
            delta += match mode {
                GradeComparison::MeanAbsolute => difference.abs(),
                GradeComparison::AverageGrade => difference,
            };
            count += 1;
        }
        (count, delta)
    };
    let mut rank = listing.mod_rank;
    let (mut count, mut delta) = compare(rank);
    // Some unranked listings quote max-rank values. Require two corroborating
    // buffs before overriding the listed rank, and never mix scales.
    if count == 0 && listing.mod_rank == 0 {
        let max_rank = compare(MAX_RANK);
        if max_rank.0 >= 2 {
            rank = MAX_RANK;
            (count, delta) = max_rank;
        }
    }
    let same_type = buffs == owned.buffs.len() && curses == owned.curses.len();
    ListingComparison {
        grade_difference: (count > 0).then(|| (delta / count as f64).abs()),
        difference_scale: same_type.then(|| (owned.rank as f64 + 1.0) / (rank as f64 + 1.0)),
    }
}

/// How alike a listing is to a riven, 0–100, compared on warframe.market
/// attribute names; also returns which listing attributes matched. A stat
/// matches only as the same buff or curse (a +Multishot buff is no match for a
/// −Multishot curse). The score is the weighted share of all distinct stats the
/// two have in common (original: `computeRivenStatSimilarity`, unweighted and
/// blind to sign), with a curse counting half a buff: buffs decide what a riven
/// is used for and sells at. Each extra or missing buff or curse multiplies
/// the score by 0.8, so a 3P1N compared with a 2P gets a factor of 0.64.
/// The selected grade difference across matching buffs reduces the result by up to 10%.
pub fn similarity(mine: &[(&str, bool)], listing: &[(String, f64, bool)], grade_difference: f64) -> (f64, Vec<bool>) {
    let weight = |positive: bool| if positive { 1.0 } else { 0.5 };
    let mine: Vec<(&str, bool)> = mine.iter().filter_map(|&(t, p)| Some((super::wfm_riven_search::wfm_attribute(t)?, p))).collect();
    if mine.is_empty() || listing.is_empty() {
        return (0.0, vec![false; listing.len()]);
    }
    let matched: Vec<bool> = listing.iter().map(|(a, _, p)| mine.contains(&(a.as_str(), *p))).collect();
    let hits: f64 = listing.iter().zip(&matched).filter(|(_, m)| **m).map(|((_, _, p), _)| weight(*p)).sum();
    let total: f64 = mine.iter().map(|(_, p)| weight(*p)).sum::<f64>() + listing.iter().map(|(_, _, p)| weight(*p)).sum::<f64>();
    let my_buffs = mine.iter().filter(|(_, positive)| *positive).count();
    let their_buffs = listing.iter().filter(|(_, _, positive)| *positive).count();
    let my_curses = mine.len() - my_buffs;
    let their_curses = listing.len() - their_buffs;
    let difference = my_buffs.abs_diff(their_buffs) + my_curses.abs_diff(their_curses);
    let type_multiplier = 0.8_f64.powi(difference as i32);
    let grade_multiplier = 1.0 - 0.10 * grade_difference.clamp(0.0, 1.0);
    let score = hits / (total - hits) * type_multiplier * grade_multiplier;
    (score * 100.0, matched)
}

/// Letter grade of a roll (original: `floatToGrade`).
pub fn roll_grade(roll: f64, curse: bool) -> &'static str {
    let f = if curse { 1.0 - roll } else { roll };
    let score = -10.0 + 20.0 * f;
    const GRADES: [(f64, &str); 10] = [
        (9.5, "S"),
        (7.5, "A+"),
        (5.5, "A"),
        (3.5, "A-"),
        (1.5, "B+"),
        (-1.5, "B"),
        (-3.5, "B-"),
        (-5.5, "C+"),
        (-7.5, "C"),
        (-9.5, "C-"),
    ];
    GRADES.iter().find(|(min, _)| score >= *min).map(|(_, g)| *g).unwrap_or("F")
}

/// Endo from dissolving (original: `rivenDissolveEndo`).
pub fn dissolve_endo(mastery: u32, rank: u32, rerolls: u32) -> u32 {
    let mr = mastery.clamp(8, 16) as i64;
    let rank = rank.min(8);
    let total = 100 * (mr - 8) + (22.5 * 2f64.powi(rank as i32)).floor() as i64 + 200 * rerolls as i64 - 7;
    total.max(0) as u32
}

/// Faction damage is the only stat the card prints as a factor; Initial Combo
/// is a plain combo count ("+21.3"), not "x1+v" (issue #10).
pub fn is_multiplier(tag: &str) -> bool {
    tag.contains("FactionDamage")
}

fn round_stat(raw: f64, percent: bool) -> f64 {
    if percent { (raw * 1000.0).round() / 10.0 } else { (raw * 100.0).round() / 100.0 }
}

/// Where a stat sits on a riven: buff or curse, how many of each the riven
/// has, its rank and its weapon's disposition.
#[derive(Debug, Clone, Copy)]
pub struct StatContext {
    pub positive: bool,
    pub buffs: usize,
    pub curses: usize,
    pub rank: u32,
    pub disposition: f64,
}

/// The card value of one stat (`roll` 0..1 inside its range), as `decode` and
/// the calculator print it.
pub fn card_value(entry: Option<&super::riven_data::RivenEntry>, tag: &str, roll: f64, cx: StatContext) -> f64 {
    let base = entry.map(|e| e.base).unwrap_or(0.0);
    let percent = entry.map(|e| e.unit).unwrap_or("%") == "%";
    let multiplier = is_multiplier(tag);
    let atten = SPECIFIC_FIT_ATTEN * cx.disposition * BASE_DRAIN;
    let lvl = (cx.rank + 1) as f64;
    let roll_mul = 0.9 + 0.2 * roll;
    let (nb, nc) = (cx.buffs.min(5), cx.curses.min(5));
    if cx.positive {
        let raw = base * atten * 1.25f64.powi(nc as i32) * roll_mul * NUM_BUFFS_ATTEN[nb] * lvl;
        let v = round_stat(raw, percent && !multiplier);
        if multiplier { ((1.0 + v) * 100.0).round() / 100.0 } else { v }
    } else {
        let raw = base.abs() * atten * roll_mul * NUM_BUFFS_CURSE_ATTEN[nb] * NUM_BUFFS_ATTEN[nc] * lvl;
        let m = round_stat(raw, percent && !multiplier);
        if multiplier {
            ((1.0 - m) * 100.0).round() / 100.0
        } else if base > 0.0 {
            -m
        } else {
            m
        }
    }
}

/// Riven disposition: 1.2 for every weapon that takes one since DE flattened
/// dispositions (checked against the live export).
pub const DISPOSITION: f64 = 1.2;

/// The stat counts a riven can roll.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Setup {
    #[default]
    TwoBuffs,
    TwoBuffsCurse,
    ThreeBuffs,
    ThreeBuffsCurse,
}

impl Setup {
    pub const ALL: [Setup; 4] = [Setup::TwoBuffs, Setup::TwoBuffsCurse, Setup::ThreeBuffs, Setup::ThreeBuffsCurse];

    pub fn label(self) -> &'static str {
        match self {
            Setup::TwoBuffs => "2 buffs",
            Setup::TwoBuffsCurse => "2 buffs + curse",
            Setup::ThreeBuffs => "3 buffs",
            Setup::ThreeBuffsCurse => "3 buffs + curse",
        }
    }

    pub fn buffs(self) -> usize {
        if matches!(self, Setup::ThreeBuffs | Setup::ThreeBuffsCurse) { 3 } else { 2 }
    }

    pub fn curses(self) -> usize {
        usize::from(matches!(self, Setup::TwoBuffsCurse | Setup::ThreeBuffsCurse))
    }

    /// (buff, curse) strength at max rank, as a multiple of base × disposition × 90
    /// (the usual way to quote them): buffs ×0.99, ×1.2375, ×0.75, ×0.9375 and
    /// the curse ×0.495, ×0.75, in [`Setup::ALL`] order.
    pub fn factors(self) -> (f64, Option<f64>) {
        let (nb, nc) = (self.buffs(), self.curses());
        let max_rank = (MAX_RANK + 1) as f64;
        let scale = SPECIFIC_FIT_ATTEN * BASE_DRAIN * max_rank / 90.0;
        let buff = scale * 1.25f64.powi(nc as i32) * NUM_BUFFS_ATTEN[nb];
        let curse = (nc > 0).then(|| scale * NUM_BUFFS_CURSE_ATTEN[nb] * NUM_BUFFS_ATTEN[nc]);
        (buff, curse)
    }
}

/// A stat's card values at the worst and best roll.
#[derive(Debug, Clone)]
pub struct StatRange {
    pub tag: String,
    pub name: String,
    /// Card values at roll 0 and roll 1; for a curse the second is the harsher one.
    pub low: f64,
    pub high: f64,
    multiplier: bool,
    unit: &'static str,
}

impl StatRange {
    /// "+90.1% to +110.2%".
    pub fn text(&self) -> String {
        format!("{} to {}", card_text(self.low, self.multiplier, self.unit), card_text(self.high, self.multiplier, self.unit))
    }
}

/// Every stat a riven type can roll, as a buff and (if the setup has one) as a
/// curse, with its range at `rank` (original: browse.wf's riven calculator).
pub fn stat_ranges(tables: &super::riven_data::RivenTables, riven_type: &str, setup: Setup, rank: u32) -> (Vec<StatRange>, Vec<StatRange>) {
    let range = |positive: bool| -> Vec<StatRange> {
        let cx = StatContext { positive, buffs: setup.buffs(), curses: setup.curses(), rank, disposition: DISPOSITION };
        tables
            .entries(riven_type)
            .iter()
            .map(|e| {
                let multiplier = is_multiplier(&e.tag);
                StatRange {
                    tag: e.tag.clone(),
                    name: e.name.clone(),
                    low: card_value(Some(e), &e.tag, 0.0, cx),
                    high: card_value(Some(e), &e.tag, 1.0, cx),
                    multiplier,
                    unit: if multiplier { "" } else { e.unit },
                }
            })
            .collect()
    };
    (range(true), if setup.curses() > 0 { range(false) } else { Vec::new() })
}

/// Card values, grades and name for an unveiled riven; None when its weapon or
/// its disposition is missing from the game data.
pub fn decode(
    riven: &OwnedRiven,
    tables: &super::riven_data::RivenTables,
    good_rolls: Option<&super::riven_good_rolls::GoodRolls>,
) -> Option<DecodedRiven> {
    let compat = riven.weapon.as_deref()?;
    let disposition = tables.disposition(compat)?;
    let weapon_name = tables.weapon_name(compat)?.to_string();
    let (nb, nc) = (riven.buffs.len(), riven.curses.len());
    let mut stats = Vec::new();
    for (stat, positive) in riven.buffs.iter().map(|s| (s, true)).chain(riven.curses.iter().map(|s| (s, false))) {
        let entry = tables.entry(&riven.item_type, &stat.tag);
        let unit = entry.map(|e| e.unit).unwrap_or("%");
        let multiplier = is_multiplier(&stat.tag);
        let cx = StatContext { positive, buffs: nb, curses: nc, rank: riven.rank, disposition };
        let value = card_value(entry, &stat.tag, stat.roll, cx);
        stats.push(DecodedStat {
            name: entry.map(|e| e.name.clone()).unwrap_or_else(|| stat.label(riven.is_melee())),
            tag: stat.tag.clone(),
            value,
            multiplier,
            unit: if multiplier { "" } else { unit },
            positive,
            roll: stat.roll,
            grade: roll_grade(stat.roll, !positive),
        });
    }
    let avg = if nb == 0 { 0.5 } else { riven.buffs.iter().map(|b| b.roll).sum::<f64>() / nb as f64 };
    let attr_grade = good_rolls.and_then(|g| g.get(&weapon_name, tables)).map(|data| {
        let buffs: Vec<&str> = riven.buffs.iter().map(|b| b.tag.as_str()).collect();
        let curses: Vec<&str> = riven.curses.iter().map(|c| c.tag.as_str()).collect();
        super::riven_good_rolls::grade(data, &buffs, &curses)
    });
    let buffs: Vec<(String, f64)> = riven.buffs.iter().map(|b| (b.tag.clone(), b.roll)).collect();
    Some(DecodedRiven {
        weapon_name,
        suffix: tables.suffix(&riven.item_type, &buffs),
        disposition,
        stats,
        grade: roll_grade(avg, false),
        perfect: avg,
        attr_grade,
        endo: dissolve_endo(riven.mastery_req, riven.rank, riven.rerolls),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_factors() {
        let f: Vec<(f64, Option<f64>)> = Setup::ALL.iter().map(|s| s.factors()).collect();
        let near = |a: f64, b: f64| (a - b).abs() < 1e-4;
        let expected = [(0.99, None), (1.2375, Some(0.495)), (0.75, None), (0.9375, Some(0.75))];
        for ((buff, curse), (eb, ec)) in f.iter().zip(expected) {
            assert!(near(*buff, eb), "{buff} vs {eb}");
            assert_eq!(curse.is_some(), ec.is_some());
            if let (Some(c), Some(e)) = (curse, ec) {
                assert!(near(*c, e), "{c} vs {e}");
            }
        }
    }

    #[test]
    fn listing_differences_use_card_units() {
        assert_eq!(listing_stat_text("Multishot", 111.1, "%", false, Some((109.3, 1.0))), "+111.1% Multishot [+1.8%]");
        assert_eq!(listing_stat_text("Zoom", -35.2, "%", false, Some((-30.0, 1.0))), "-35.2% Zoom [-5.2%]");
        assert_eq!(listing_stat_text("Initial Combo", 21.3, "", false, None), "+21.3 Initial Combo");
        assert_eq!(listing_stat_text("Combo Duration", 6.0, "s", false, Some((7.5, 1.0))), "+6s Combo Duration [-1.5s]");
        assert_eq!(listing_stat_text("Damage to Corpus", 1.3, "", true, Some((1.25, 1.0))), "x1.3 Damage to Corpus [+0.05x]");
        assert_eq!(listing_stat_text("Multishot", 12.3, "%", false, Some((109.3, 9.0))), "+12.3% Multishot [+1.4%]");
        assert_eq!(listing_stat_text("Zoom", -35.2, "%", false, Some((-4.0, 1.0 / 9.0))), "-35.2% Zoom [+0.1%]");
        assert_eq!(listing_stat_text("Damage to Corpus", 1.05, "", true, Some((1.3, 9.0))), "x1.05 Damage to Corpus [+0.15x]");
    }

    #[test]
    fn rounded_listing_values_keep_endpoint_grades() {
        let roll = |value| listing_roll(value, 160.4, 196.0, true);
        assert_eq!(roll(160.0), Some(0.0));
        assert_eq!(roll(160.3), Some(0.0));
        assert_eq!(roll(196.1), Some(1.0));
        assert_eq!(roll(197.0), None);
        assert_eq!(roll(160.2), None);
        assert_eq!(listing_roll(196.0, 160.4, 195.45, true), Some(1.0));
        assert_eq!(listing_roll(196.0, 160.4, 195.44, true), None);
        assert_eq!(listing_roll(2.0, 2.4, 3.0, false), None);
        assert_eq!(listing_roll(2.0, 2.1, 3.0, false), Some(0.0));
        assert_eq!(listing_roll(-10.1, -8.0, -10.0, true), Some(1.0));
        assert_eq!(listing_roll(1.0, 1.0, 1.0, false), None);
    }

    #[test]
    fn card_value_matches_setup_factor() {
        let entry = super::super::riven_data::RivenEntry {
            tag: "WeaponCritChanceMod".into(),
            base: 0.016666,
            name: "Critical Chance".into(),
            unit: "%",
            prefix: String::new(),
            suffix: String::new(),
        };
        // Rank 8 rifle crit chance, 2 buffs: 0.016666 × 1.2 × 90 × 0.99 = 178.2%, ±10%.
        let cx = StatContext { positive: true, buffs: 2, curses: 0, rank: MAX_RANK, disposition: DISPOSITION };
        assert_eq!(card_value(Some(&entry), &entry.tag, 0.0, cx), 160.4);
        assert_eq!(card_value(Some(&entry), &entry.tag, 1.0, cx), 196.0);
        // As the curse of 2 buffs + curse: 0.495 of the same, negative.
        let curse = StatContext { positive: false, curses: 1, ..cx };
        assert_eq!(card_value(Some(&entry), &entry.tag, 1.0, curse), -98.0);
    }

    #[test]
    fn every_stat_has_a_label_and_market_name() {
        for tag in crate::config::game_tables::RIVEN_STAT_TAGS {
            assert_ne!(crate::config::game_tables::riven_stat_label(tag, false), tag, "no label for {tag}");
            assert!(crate::services::wfm_riven_search::wfm_attribute(tag).is_some(), "no warframe.market name for {tag}");
        }
        assert!(super::is_multiplier("WeaponFactionDamageTechrot"), "new factions print as x1.05");
        assert!(!super::is_multiplier("WeaponMeleeComboInitialBonusMod"), "Initial Combo prints as +21.3");
    }

    #[test]
    fn overall_grade_averages_only_buffs() {
        let mut tables = crate::services::riven_data::RivenTables::default();
        tables.add_weapons(&[serde_json::json!({"uniqueName": "/W/Gun", "name": "Gun", "omegaAttenuation": 1.2})]);
        let mut riven = parse_owned(&serde_json::json!({
            "ItemType": "/Lotus/Upgrades/Mods/Randomized/LotusRifleRandomModRare",
            "UpgradeFingerprint": r#"{"compat":"/W/Gun","buffs":[{"Tag":"WeaponCritChanceMod","Value":0},{"Tag":"WeaponCritDamageMod","Value":1073741823}],"curses":[{"Tag":"WeaponZoomFovMod","Value":0}]}"#
        })).unwrap();
        for (roll, grade) in [(0.0, "S"), (1.0, "F")] {
            riven.curses[0].roll = roll;
            let decoded = decode(&riven, &tables, None).unwrap();
            assert_eq!((decoded.perfect, decoded.grade), (0.5, "B"));
            assert_eq!(decoded.stats[2].grade, grade);
        }
    }

    #[test]
    fn ammo_efficiency_reads_like_heavy_attack_efficiency() {
        use super::{OwnedRiven, RivenStat, decode};
        use serde_json::json;
        let rifle = "/Lotus/Upgrades/Mods/Randomized/LotusRifleRandomModRare";
        let entry = |tag: &str, value: f64, loc: &str| json!({"tag": tag, "upgradeValues": [{"value": value, "locTag": loc}]});
        let mut tables = crate::services::riven_data::RivenTables::default();
        tables.add_weapons(&[json!({"uniqueName": "/W/Gun", "name": "Gun", "omegaAttenuation": 1.2})]);
        tables.add_mods(&[json!({"uniqueName": rifle, "upgradeEntries": [
            entry("WeaponAmmoEfficiency", -0.005, "|val|% Ammo Efficiency"),
            entry("WeaponRecoilReductionMod", -0.0099, "|val|% Weapon Recoil"),
        ]})]);
        let stat = |tag: &str| RivenStat { tag: tag.into(), roll: 0.5 };
        let riven = |buffs: Vec<RivenStat>, curses: Vec<RivenStat>| OwnedRiven {
            item_id: None,
            item_type: rifle.into(),
            riven_type: "Rifle".into(),
            weapon: Some("/W/Gun".into()),
            mastery_req: 8,
            rank: 8,
            rerolls: 0,
            polarity: None,
            buffs,
            curses,
            challenge: None,
            pending: None,
        };
        let buff = decode(&riven(vec![stat("WeaponAmmoEfficiency")], vec![]), &tables, None).unwrap();
        assert!(buff.stats[0].value > 0.0, "buff reads +X% Ammo Efficiency");
        assert!(buff.stats[0].value_text().starts_with('+'));
        let curse = decode(&riven(vec![stat("WeaponRecoilReductionMod")], vec![stat("WeaponAmmoEfficiency")]), &tables, None).unwrap();
        assert!(curse.stats[1].value < 0.0, "curse reads -X% Ammo Efficiency");
        assert!(curse.stats[0].value < 0.0, "recoil buff still reads -X% Weapon Recoil");
    }

    #[test]
    fn a_riven_locked_to_a_base_class_names_the_weapon() {
        let entry = serde_json::json!({
            "ItemType": "/Lotus/Upgrades/Mods/Randomized/LotusShotgunRandomModRare",
            "UpgradeFingerprint": r#"{"compat":"/Lotus/Weapons/Tenno/Shotgun/QuadShotgunBase","lvlReq":10,"lvl":0,"rerolls":1,"pol":"AP_ATTACK","buffs":[{"Tag":"WeaponCritChanceMod","Value":300000000}],"curses":[]}"#
        });
        assert_eq!(parse_owned(&entry).unwrap().weapon.as_deref(), Some("/Lotus/Weapons/Tenno/Shotgun/QuadShotgun"));
        assert_eq!(compat_weapon("/Lotus/Weapons/Tenno/Melee/Dagger/DarkDaggerBase"), "/Lotus/Weapons/Tenno/Melee/Dagger/DarkDagger");
        assert_eq!(compat_weapon("/Lotus/Weapons/Tenno/Pistol/BurstPistol"), "/Lotus/Weapons/Tenno/Pistol/BurstPistol");
    }

    #[test]
    fn a_cycled_riven_carries_its_pending_roll() {
        use serde_json::json;
        let entry = json!({
            "ItemType": "/Lotus/Upgrades/Mods/Randomized/LotusRifleRandomModRare",
            "ItemId": {"$oid": "b"},
            "UpgradeFingerprint": r#"{"compat":"/W/Gun","lvlReq":12,"lvl":8,"rerolls":4,"pol":"AP_ATTACK","buffs":[{"Tag":"WeaponCritChanceMod","Value":300000000}],"curses":[]}"#,
            "PendingRerollFingerprint": r#"{"compat":"/W/Gun","lvlReq":12,"lvl":8,"rerolls":4,"pol":"AP_ATTACK","buffs":[{"Tag":"WeaponCritChanceMod","Value":300000000},{"Tag":"WeaponCritDamageMod","Value":1073741823}],"curses":[{"Tag":"WeaponZoomFovMod","Value":0}]}"#
        });
        let riven = parse_owned(&entry).unwrap();
        assert_eq!(riven.buffs.len(), 1);
        let pending = riven.pending.as_deref().unwrap();
        assert_eq!(pending.item_id.as_deref(), Some("b"));
        assert_eq!(pending.rerolls, 4);
        assert_eq!(pending.buffs.iter().map(|b| b.tag.as_str()).collect::<Vec<_>>(), ["WeaponCritChanceMod", "WeaponCritDamageMod"]);
        assert_eq!(pending.buffs[1].roll, 1.0);
        assert_eq!(pending.curses[0].tag, "WeaponZoomFovMod");
        assert!(pending.pending.is_none());

        // Kept or rejected: the field is gone (or emptied).
        let mut settled = entry.clone();
        settled["PendingRerollFingerprint"] = json!("");
        assert!(parse_owned(&settled).unwrap().pending.is_none());
    }

    #[test]
    fn similarity() {
        let rounded = |mine: &[(&str, bool)], listing: &[(String, f64, bool)], difference| {
            let (pct, matched) = super::similarity(mine, listing, difference);
            (pct.round() as u32, matched)
        };
        let listing = |a: &[(&str, bool)]| a.iter().map(|&(n, p)| (n.to_string(), 0.0, p)).collect::<Vec<_>>();
        let score = |l: &[(&str, bool)]| rounded(&[("WeaponCritDamageMod", true), ("WeaponFireIterationsMod", true), ("WeaponZoomFovMod", false)], &listing(l), 0.0);

        let (pct, matched) = score(&[("critical_damage", true), ("multishot", true), ("zoom", false)]);
        assert_eq!((pct, matched), (100, vec![true, true, true]));
        let no_curse = score(&[("critical_damage", true), ("multishot", true)]).0;
        let extra_buff = score(&[("critical_damage", true), ("multishot", true), ("toxin_damage", true), ("zoom", false)]).0;
        let other_curse = score(&[("critical_damage", true), ("multishot", true), ("recoil", false)]).0;
        let (flipped, matched) = score(&[("critical_damage", true), ("multishot", true), ("zoom", true)]);
        let one_buff = score(&[("critical_damage", true), ("status_chance", true), ("zoom", false)]).0;
        assert_eq!([no_curse, extra_buff, other_curse, flipped, one_buff], [64, 57, 67, 37, 43]);
        assert_eq!(matched, vec![true, true, false], "a buff is no match for the same stat as a curse");

        let mine = [("WeaponCritChanceMod", true), ("WeaponCritDamageMod", true), ("WeaponFireIterationsMod", true), ("WeaponZoomFovMod", false)];
        let mut buffs = listing(&[("critical_chance", true), ("critical_damage", true), ("multishot", true)]);
        assert_eq!(rounded(&mine, &buffs[..2], 0.0).0, 37);
        assert_eq!(rounded(&mine, &buffs, 0.0).0, 69);
        buffs.push(("recoil".into(), 0.0, false));
        assert_eq!(rounded(&mine, &buffs, 0.0).0, 75);

        assert_eq!(rounded(&[("WeaponMeleeDamageMod", true)], &listing(&[("base_damage_/_melee_damage", true)]), 0.0).0, 100);
    }

    #[test]
    fn riven_types() {
        assert!(super::is_riven_type("/Lotus/Upgrades/Mods/Randomized/LotusRifleRandomModRare"));
        assert!(!super::is_riven_type("/Lotus/Upgrades/Mods/Randomized/RawRifleRandomMod"));
        assert_eq!(super::riven_type_label("/Lotus/Upgrades/Mods/Randomized/LotusModularPistolRandomModRare"), "Kitgun");
        assert_eq!(super::riven_type_label("/Lotus/Upgrades/Mods/Randomized/PlayerMeleeWeaponRandomModRare"), "Melee");
    }
}
