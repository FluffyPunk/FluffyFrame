//! Weekly content the world state doesn't carry (new in FluffyFrame, no original):
//! fixed rotations (The Circuit, Bird 3's Archon Shard, Maroo's Ayatan hunt), the
//! static weekly vendor stock, browse.wf's Steel Path Incursion list and Acrithis's
//! stock as reported on the wiki.
//!
//! Rotations are counted in whole weeks from an anchor Monday at which the table's
//! first entry was live; every reset is Monday 00:00 UTC.

use chrono::{DateTime, Duration, TimeZone, Utc};

use super::world_state::next_weekly_reset;
use super::{http, json_cache};
use crate::config::constants::{ACRITHIS_TTL, ACRITHIS_URL, SP_INCURSIONS_TTL, SP_INCURSIONS_URL};

/// Monday 00:00 UTC that opened the week `now` is in.
pub fn week_start(now: DateTime<Utc>) -> DateTime<Utc> {
    next_weekly_reset(now) - Duration::weeks(1)
}

/// Position in a `len`-week cycle whose first week started at `anchor`.
fn cycle_index(now: DateTime<Utc>, anchor: DateTime<Utc>, len: usize) -> usize {
    let weeks = (week_start(now) - anchor).num_weeks();
    weeks.rem_euclid(len as i64) as usize
}

fn monday(y: i32, m: u32, d: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, m, d, 0, 0, 0).unwrap()
}

/// Normal Circuit Warframe choices, Week 1 first (wiki: The Circuit).
const CIRCUIT_NORMAL: [[&str; 3]; 11] = [
    ["Excalibur", "Trinity", "Ember"],
    ["Loki", "Mag", "Rhino"],
    ["Ash", "Frost", "Nyx"],
    ["Saryn", "Vauban", "Nova"],
    ["Nekros", "Valkyr", "Oberon"],
    ["Hydroid", "Mirage", "Limbo"],
    ["Mesa", "Chroma", "Atlas"],
    ["Ivara", "Inaros", "Titania"],
    ["Nidus", "Octavia", "Harrow"],
    ["Gara", "Khora", "Revenant"],
    ["Garuda", "Baruuk", "Hildryn"],
];

/// Steel Path Circuit Incarnon Genesis choices, Week 1 (A) first.
const CIRCUIT_STEEL_PATH: [[&str; 5]; 9] = [
    ["Braton", "Lato", "Skana", "Paris", "Kunai"],
    ["Boar", "Gammacor", "Angstrum", "Gorgon", "Anku"],
    ["Bo", "Latron", "Furis", "Furax", "Strun"],
    ["Lex", "Magistar", "Boltor", "Bronco", "Ceramic Dagger"],
    ["Torid", "Dual Toxocyst", "Dual Ichor", "Miter", "Atomos"],
    ["Ack & Brunt", "Soma", "Vasto", "Nami Solo", "Burston"],
    ["Zylok", "Sibear", "Dread", "Despair", "Hate"],
    ["Dera", "Sybaris", "Cestra", "Sicarus", "Okina"],
    ["Vectis", "Stug", "Ballistica", "Destreza", "Obex"],
];

#[derive(Debug, Clone, PartialEq)]
pub struct CircuitWeek {
    pub starts: DateTime<Utc>,
    pub normal: &'static [&'static str],
    pub steel_path: &'static [&'static str],
}

/// The Circuit's choices `offset` weeks after the one `now` is in.
pub fn circuit_week(now: DateTime<Utc>, offset: i64) -> CircuitWeek {
    let at = now + Duration::weeks(offset);
    CircuitWeek {
        starts: week_start(at),
        normal: &CIRCUIT_NORMAL[cycle_index(at, monday(2023, 5, 1), CIRCUIT_NORMAL.len())],
        steel_path: &CIRCUIT_STEEL_PATH[cycle_index(at, monday(2026, 4, 27), CIRCUIT_STEEL_PATH.len())],
    }
}

/// Whether the table agrees with the live world state's choices (names as
/// `split_camel` gives them, so "DualToxocyst" is "Dual Toxocyst"). DE has grown
/// the tables before; on a mismatch only the live week can be trusted.
pub fn circuit_matches(week: &CircuitWeek, normal: &[String], steel_path: &[String]) -> bool {
    let same = |table: &[&str], live: &[String]| {
        live.is_empty() || (table.len() == live.len() && live.iter().all(|l| table.iter().any(|t| t.eq_ignore_ascii_case(l))))
    };
    same(week.normal, normal) && same(week.steel_path, steel_path)
}

/// Bird 3's weekly Archon Shard: (shard name, unique name), Azure first.
const BIRD3_SHARDS: [(&str, &str); 3] = [
    ("Azure Archon Shard", "/Lotus/Types/Gameplay/NarmerSorties/ArchonCrystalBoreal"),
    ("Amber Archon Shard", "/Lotus/Types/Gameplay/NarmerSorties/ArchonCrystalNira"),
    ("Crimson Archon Shard", "/Lotus/Types/Gameplay/NarmerSorties/ArchonCrystalAmar"),
];

pub fn bird3_shard(now: DateTime<Utc>) -> (&'static str, &'static str) {
    BIRD3_SHARDS[cycle_index(now, monday(2026, 11, 23), BIRD3_SHARDS.len())]
}

/// Maroo's weekly Ayatan Treasure Hunt sculpture (wiki: Maroo, Weekly Mission).
const MAROO_SCULPTURES: [(&str, &str); 6] = [
    ("Ayatan Sah Sculpture", "/Lotus/Types/Items/FusionTreasures/OroFusexA"),
    ("Ayatan Ayr Sculpture", "/Lotus/Types/Items/FusionTreasures/OroFusexB"),
    ("Ayatan Orta Sculpture", "/Lotus/Types/Items/FusionTreasures/OroFusexC"),
    ("Ayatan Vaya Sculpture", "/Lotus/Types/Items/FusionTreasures/OroFusexD"),
    ("Ayatan Piv Sculpture", "/Lotus/Types/Items/FusionTreasures/OroFusexE"),
    ("Ayatan Valana Sculpture", "/Lotus/Types/Items/FusionTreasures/OroFusexG"),
];

pub fn maroo_sculpture(now: DateTime<Utc>) -> (&'static str, &'static str) {
    MAROO_SCULPTURES[cycle_index(now, monday(2026, 11, 16), MAROO_SCULPTURES.len())]
}

/// One weekly vendor offer. Names are game text (English, like the rest of the item data).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Offer {
    pub name: &'static str,
    /// Item shown as the icon, when the export has one.
    pub icon: Option<&'static str>,
    pub cost: u32,
    /// Currency's unique name (its icon and name come from the item database).
    pub currency: &'static str,
    /// Purchases allowed per week.
    pub weekly_limit: u32,
}

const KUVA: &str = "/Lotus/Types/Items/MiscItems/Kuva";
const RIVEN_SLIVER: &str = "/Lotus/Types/Items/MiscItems/RivenFragment";
pub const PATHOS_CLAMP: &str = "/Lotus/Types/Gameplay/Duviri/Resource/DuviriDragonDropItem";

const fn offer(name: &'static str, icon: Option<&'static str>, cost: u32, currency: &'static str, weekly_limit: u32) -> Offer {
    Offer { name, icon, cost, currency, weekly_limit }
}

pub const STEEL_ESSENCE: &str = super::inventory::STEEL_ESSENCE_ITEM;

/// Teshin's standing Kuva offer next to the weekly rotation (PEP `TeshinHardModeVendorManifest`).
pub const TESHIN_KUVA: Offer = offer("10,000 Kuva", Some(KUVA), 15, STEEL_ESSENCE, 25);

/// Archimedean Yonta (Zariman): Kuva for Voidplume Pinions.
pub const YONTA: [Offer; 1] = [offer("35,000 Kuva", Some(KUVA), 5, "/Lotus/Types/Gameplay/Zariman/Resources/VoidAngelItem", 1)];

/// Cephalon Melica (Yuvan Peak): Kuva for Entropic Kuva, four times a week.
pub const MELICA: [Offer; 1] = [offer("10,500 Kuva", Some(KUVA), 150, "/Lotus/Types/Gameplay/Zariman/Resources/EntropicKuvaItem", 4)];

/// Nightcap (Fortuna): Kuva for Fergolyte at journal rank 3, always in his
/// weekly stock (PEP `NightcapVendorManifest`).
pub const NIGHTCAP: [Offer; 1] = [offer("14,000 Kuva", Some(KUVA), 75, "/Lotus/Types/Items/MiscItems/MushroomFood", 3)];

/// Palladino (Iron Wake): weekly Riven Sliver offerings.
pub const PALLADINO: [Offer; 8] = [
    offer("6,000 Endo", None, 10, RIVEN_SLIVER, 1),
    offer("35,000 Kuva", Some(KUVA), 10, RIVEN_SLIVER, 1),
    offer("150,000 Credits", None, 5, RIVEN_SLIVER, 1),
    offer("Requiem Ultimatum", Some("/Lotus/Types/Restoratives/Consumable/NemesisBait"), 10, RIVEN_SLIVER, 1),
    offer("Requiem Relic (each)", Some("/Lotus/Types/Game/Projections/T5VoidProjectionImmortalABronze"), 10, RIVEN_SLIVER, 10),
    offer("Veiled Riven Mod", None, 10, RIVEN_SLIVER, 2),
    offer("Riven Transmuter", Some("/Lotus/Types/Gameplay/Eidolon/Resources/SentientSecretItem"), 10, RIVEN_SLIVER, 3),
    offer("Veiled Riven Cipher", Some("/Lotus/Types/Items/MiscItems/RivenIdentifier"), 10, RIVEN_SLIVER, 1),
];

/// Everything Acrithis can stock in his weekly rotation, keyed by the wiki's item
/// name (the `Current_Offerings` page must use exactly these).
const ACRITHIS_POOL: [(&str, Offer); 15] = [
    ("Orokin Reactor", offer("Orokin Reactor Blueprint", Some("/Lotus/Types/Recipes/Components/OrokinReactorBlueprint"), 20, PATHOS_CLAMP, 1)),
    ("Orokin Catalyst", offer("Orokin Catalyst Blueprint", Some("/Lotus/Types/Recipes/Components/OrokinCatalystBlueprint"), 20, PATHOS_CLAMP, 1)),
    ("Exilus Warframe Adapter", offer("Exilus Warframe Adapter", Some("/Lotus/Types/Items/MiscItems/UtilityUnlocker"), 20, PATHOS_CLAMP, 1)),
    ("Exilus Weapon Adapter", offer("Exilus Weapon Adapter", Some("/Lotus/Types/Items/MiscItems/WeaponUtilityUnlocker"), 20, PATHOS_CLAMP, 1)),
    ("Primary Arcane Adapter", offer("Primary Arcane Adapter", Some("/Lotus/Types/Items/MiscItems/WeaponPrimaryArcaneUnlocker"), 25, PATHOS_CLAMP, 1)),
    ("Secondary Arcane Adapter", offer("Secondary Arcane Adapter", Some("/Lotus/Types/Items/MiscItems/WeaponSecondaryArcaneUnlocker"), 25, PATHOS_CLAMP, 1)),
    ("Forma", offer("Forma Blueprint", Some("/Lotus/Types/Recipes/Components/FormaBlueprint"), 10, PATHOS_CLAMP, 1)),
    ("Melee Riven Mod", offer("Melee Riven Mod", Some("/Lotus/Upgrades/Mods/Randomized/RawMeleeRandomMod"), 15, PATHOS_CLAMP, 1)),
    ("Pistol Riven Mod", offer("Pistol Riven Mod", Some("/Lotus/Upgrades/Mods/Randomized/RawPistolRandomMod"), 15, PATHOS_CLAMP, 1)),
    ("Rifle Riven Mod", offer("Rifle Riven Mod", Some("/Lotus/Upgrades/Mods/Randomized/RawRifleRandomMod"), 15, PATHOS_CLAMP, 1)),
    ("Kitgun Riven Mod", offer("Kitgun Riven Mod", Some("/Lotus/Upgrades/Mods/Randomized/RawModularPistolRandomMod"), 15, PATHOS_CLAMP, 1)),
    ("Zaw Riven Mod", offer("Zaw Riven Mod", Some("/Lotus/Upgrades/Mods/Randomized/RawModularMeleeRandomMod"), 15, PATHOS_CLAMP, 1)),
    ("Shotgun Riven Mod", offer("Shotgun Riven Mod", Some("/Lotus/Upgrades/Mods/Randomized/RawShotgunRandomMod"), 15, PATHOS_CLAMP, 1)),
    ("Companion Weapon Riven Mod", offer("Companion Weapon Riven Mod", Some("/Lotus/Upgrades/Mods/Randomized/RawSentinelWeaponRandomMod"), 20, PATHOS_CLAMP, 1)),
    ("10,000 Kuva", offer("10,000 Kuva", Some(KUVA), 10, PATHOS_CLAMP, 1)),
];

/// Acrithis's weekly stock as last reported on the wiki.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AcrithisStock {
    /// The day someone reported it; `None` when the page gave no date.
    pub observed: Option<DateTime<Utc>>,
    pub offers: Vec<Offer>,
}

impl AcrithisStock {
    /// Reported since this week's reset, so not last week's stock.
    pub fn is_current(&self, now: DateTime<Utc>) -> bool {
        self.observed.is_some_and(|d| d >= week_start(now))
    }

    /// Reads the page's `{{#vardefine:AcrithisObserved|November 30, 2026}}` and
    /// `AcrithisItem1..5` values. Unknown item names are skipped.
    pub fn parse(raw: &str) -> Self {
        let var = |name: &str| {
            let start = raw.find(&format!("{{{{#vardefine:{name}|"))? + name.len() + 14;
            Some(raw[start..].split("}}").next()?.trim())
        };
        let observed = var("AcrithisObserved")
            .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%B %d, %Y").ok())
            .and_then(|d| d.and_hms_opt(0, 0, 0))
            .map(|d| d.and_utc());
        let offers = (1..=5)
            .filter_map(|i| var(&format!("AcrithisItem{i}")))
            .filter_map(|name| ACRITHIS_POOL.iter().find(|(k, _)| *k == name).map(|(_, o)| *o))
            .collect();
        Self { observed, offers }
    }

    pub fn load() -> crate::Result<Self> {
        let text = json_cache::fetch_cached("acrithis-offerings.txt", ACRITHIS_TTL, || http::get_text(ACRITHIS_URL))?;
        Ok(Self::parse(&text))
    }
}

/// Steel Path Incursions by UTC day, from browse.wf (`<day start>;<node>,<node>,...`).
#[derive(Debug, Clone, Default)]
pub struct SpIncursions {
    days: Vec<(i64, Vec<String>)>,
}

impl SpIncursions {
    pub fn parse(text: &str) -> Self {
        let mut days: Vec<(i64, Vec<String>)> = text
            .lines()
            .filter_map(|l| {
                let (ts, nodes) = l.trim().split_once(';')?;
                Some((ts.parse().ok()?, nodes.split(',').map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect()))
            })
            .collect();
        days.sort_by_key(|(t, _)| *t);
        Self { days }
    }

    pub fn load() -> crate::Result<Self> {
        let text = json_cache::fetch_cached("sp-incursions.txt", SP_INCURSIONS_TTL, || http::get_text(SP_INCURSIONS_URL))?;
        Ok(Self::parse(&text))
    }

    /// Node ids for the UTC day `now` is in (empty when the list doesn't reach it).
    pub fn today(&self, now: DateTime<Utc>) -> &[String] {
        let day = now.timestamp().div_euclid(86_400) * 86_400;
        self.days.binary_search_by_key(&day, |(t, _)| *t).map(|i| self.days[i].1.as_slice()).unwrap_or(&[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wednesday of the week starting Monday 2026-11-30, checked against the live
    /// world state (Circuit) and in game (Bird 3, Maroo).
    fn this_week() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 2, 15, 0, 0).unwrap()
    }

    #[test]
    fn circuit_rotation_matches_live_week() {
        let w = circuit_week(this_week(), 0);
        assert_eq!(w.starts, monday(2026, 11, 30));
        assert_eq!(w.normal, ["Excalibur", "Trinity", "Ember"]);
        assert_eq!(w.steel_path, ["Torid", "Dual Toxocyst", "Dual Ichor", "Miter", "Atomos"]);
        let live = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(circuit_matches(&w, &live(&["Excalibur", "Trinity", "Ember"]), &live(&["Torid", "Dual Toxocyst", "Dual Ichor", "Miter", "Atomos"])));
        assert!(!circuit_matches(&w, &live(&["Loki", "Mag", "Rhino"]), &[]));
        // Week 11 wraps to Week 1; Week 9 (I) wraps to Week 1 (A).
        assert_eq!(circuit_week(this_week(), 10).normal, ["Garuda", "Baruuk", "Hildryn"]);
        assert_eq!(circuit_week(this_week(), 11).normal, ["Excalibur", "Trinity", "Ember"]);
        assert_eq!(circuit_week(this_week(), 4).steel_path[0], "Vectis");
        assert_eq!(circuit_week(this_week(), 5).steel_path[0], "Braton");
    }

    #[test]
    fn bird3_and_maroo_follow_their_anchors() {
        assert_eq!(bird3_shard(this_week()).0, "Amber Archon Shard");
        assert_eq!(bird3_shard(this_week() + Duration::weeks(1)).0, "Crimson Archon Shard");
        assert_eq!(bird3_shard(this_week() + Duration::weeks(2)).0, "Azure Archon Shard");
        assert_eq!(maroo_sculpture(this_week()).0, "Ayatan Orta Sculpture");
        assert_eq!(maroo_sculpture(this_week() + Duration::weeks(4)).0, "Ayatan Sah Sculpture");
        // A Monday 00:00 belongs to the week it opens.
        assert_eq!(maroo_sculpture(monday(2026, 12, 7)).0, "Ayatan Vaya Sculpture");
    }

    #[test]
    fn acrithis_page_parses() {
        let raw = "<!-- list -->{{#vardefine:AcrithisObserved|November 30, 2026}}<!--\n-->{{#vardefine:AcrithisItem1|Exilus Warframe Adapter}}<!--\n-->{{#vardefine:AcrithisItem2|Forma}}<!--\n-->{{#vardefine:AcrithisItem3|10,000 Kuva}}<!--\n-->{{#vardefine:AcrithisItem4|Made Up}}<!--\n-->{{#vardefine:AcrithisItem5|Shotgun Riven Mod}}<!--";
        let s = AcrithisStock::parse(raw);
        assert_eq!(s.observed, Some(monday(2026, 11, 30)));
        assert_eq!(s.offers.iter().map(|o| (o.name, o.cost)).collect::<Vec<_>>(), [("Exilus Warframe Adapter", 20), ("Forma Blueprint", 10), ("10,000 Kuva", 10), ("Shotgun Riven Mod", 15)]);
        assert!(s.is_current(this_week()));
        assert!(!s.is_current(this_week() + Duration::weeks(1)));
    }

    #[test]
    fn sp_incursions_by_day() {
        let s = SpIncursions::parse("1736812800;SolNode128,SolNode709\n1736726400;SolNode27,ClanNode23\n");
        assert_eq!(s.today(Utc.timestamp_opt(1736726400 + 3600, 0).unwrap()), ["SolNode27", "ClanNode23"]);
        assert_eq!(s.today(Utc.timestamp_opt(1736812800, 0).unwrap()), ["SolNode128", "SolNode709"]);
        assert!(s.today(Utc.timestamp_opt(0, 0).unwrap()).is_empty());
    }
}
