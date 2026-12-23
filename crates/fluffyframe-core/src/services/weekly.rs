//! Weekly content the world state doesn't carry (new in FluffyFrame, no original):
//! fixed rotations (The Circuit, Bird 3's Archon Shard, Maroo's Ayatan hunt), the
//! static weekly vendor stock, browse.wf's Steel Path Incursion list, and Acrithis's
//! and Natahgasa's stock as reported on the wiki.
//!
//! Rotations are counted in whole weeks from an anchor Monday at which the table's
//! first entry was live; every reset is Monday 00:00 UTC.

use chrono::{DateTime, Datelike, Duration, TimeZone, Utc};

use super::world_state::next_weekly_reset;
use super::{http, json_cache};
use crate::config::constants::{ACRITHIS_URL, NATAHGASA_URL, SP_INCURSIONS_TTL, SP_INCURSIONS_URL, WIKI_OFFERINGS_TTL};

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
    /// `None` for a vendor that draws new prices with each week's stock (Natahgasa).
    pub price: Option<Price>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Price {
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
    Offer { name, icon, price: Some(Price { cost, currency, weekly_limit }) }
}

const fn unpriced(name: &'static str, icon: Option<&'static str>) -> Offer {
    Offer { name, icon, price: None }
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

/// Everything Natahgasa (Tau, Fornax Alliance rank 5) can stock, keyed by the wiki's
/// item name; from her wiki page's current and previously offered wares. Her
/// currencies and costs are drawn anew each week, so they come with the stock.
const NATAHGASA_POOL: [(&str, Offer); 15] = [
    ("Veiled Riven Cipher", unpriced("Veiled Riven Cipher", Some("/Lotus/Types/Items/MiscItems/RivenIdentifier"))),
    ("Riven Splicer", unpriced("Riven Splicer", Some("/Lotus/Types/Items/MiscItems/RivenSplicer"))),
    ("Omni Forma", unpriced("Omni Forma", Some("/Lotus/Types/Items/MiscItems/FormaAura"))),
    ("Umbra Forma", unpriced("Umbra Forma", Some("/Lotus/Types/Items/MiscItems/FormaUmbra"))),
    ("3 Day Mod Drop Chance Booster", unpriced("3 Day Mod Drop Chance Booster", None)),
    ("3 Day Affinity Booster", unpriced("3 Day Affinity Booster", None)),
    ("Archgun Arcane Adapter", unpriced("Archgun Arcane Adapter", Some("/Lotus/Types/Items/MiscItems/WeaponArchGunArcaneUnlocker"))),
    ("Exilus Weapon Adapter", unpriced("Exilus Weapon Adapter", Some("/Lotus/Types/Items/MiscItems/WeaponUtilityUnlocker"))),
    ("Tauforged Amber Archon Shard", unpriced("Tauforged Amber Archon Shard", Some("/Lotus/Types/Gameplay/NarmerSorties/ArchonCrystalNiraMythic"))),
    ("Tauforged Azure Archon Shard", unpriced("Tauforged Azure Archon Shard", Some("/Lotus/Types/Gameplay/NarmerSorties/ArchonCrystalBorealMythic"))),
    ("Tauforged Crimson Archon Shard", unpriced("Tauforged Crimson Archon Shard", Some("/Lotus/Types/Gameplay/NarmerSorties/ArchonCrystalAmarMythic"))),
    ("Topaz Archon Shard", unpriced("Topaz Archon Shard", Some("/Lotus/Types/Gameplay/NarmerSorties/ArchonCrystalOrange"))),
    ("Violet Archon Shard", unpriced("Violet Archon Shard", Some("/Lotus/Types/Gameplay/NarmerSorties/ArchonCrystalViolet"))),
    ("5 X Vosfor Cache", unpriced("5 X Vosfor Cache", Some("/Lotus/Types/Items/MiscItems/DistillPoints"))),
    ("5 X 20,000 Kuva", unpriced("5 X 20,000 Kuva", Some(KUVA))),
];

/// A vendor whose weekly stock players report on the wiki.
pub struct WikiVendor {
    page: Page,
    url: &'static str,
    cache_file: &'static str,
    /// What the vendor can stock, by the page's item name.
    pool: &'static [(&'static str, Offer)],
}

/// How a wiki page lays out the week's stock.
enum Page {
    /// A `<Vendor>/Current_Offerings` page of `{{#vardefine:...}}` values, with
    /// this variable prefix: `AcrithisObserved`, `AcrithisItem1`, ...
    Variables(&'static str),
    /// The vendor's own page: a `;Weekly Rotation - Updated December, 21st` line,
    /// then an `{{OfferingsBox|...}}` per item with this week's costs.
    OfferingsBoxes,
}

pub const ACRITHIS: WikiVendor =
    WikiVendor { page: Page::Variables("Acrithis"), url: ACRITHIS_URL, cache_file: "acrithis-offerings.txt", pool: &ACRITHIS_POOL };
/// Her `Current_Offerings` page is a template nobody keeps current; her own
/// page's Wares section is, and it has the week's prices.
pub const NATAHGASA: WikiVendor =
    WikiVendor { page: Page::OfferingsBoxes, url: NATAHGASA_URL, cache_file: "natahgasa-wares.txt", pool: &NATAHGASA_POOL };

/// A vendor's weekly stock as last reported on the wiki.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WikiStock {
    /// The day someone reported it; `None` when the page gave no date.
    pub observed: Option<DateTime<Utc>>,
    pub offers: Vec<StockOffer>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StockOffer {
    pub offer: Offer,
    /// This week's costs as (amount, currency's English name), all of them due,
    /// for a vendor without fixed prices; empty when the offer has its `price`.
    pub costs: Vec<(u32, String)>,
}

impl WikiStock {
    /// Reported since this week's reset, so not last week's stock.
    pub fn is_current(&self, now: DateTime<Utc>) -> bool {
        self.observed.is_some_and(|d| d >= week_start(now))
    }
}

impl WikiVendor {
    /// The stock the page reports. Item names outside the pool are skipped.
    pub fn parse(&self, raw: &str, now: DateTime<Utc>) -> WikiStock {
        match self.page {
            Page::Variables(prefix) => self.parse_variables(raw, prefix),
            Page::OfferingsBoxes => self.parse_offerings_boxes(raw, now),
        }
    }

    /// The pool's entry for a page's item name, which may write numbers with or
    /// without thousands separators ("5 X 20000 Kuva").
    fn find(&self, name: &str) -> Option<Offer> {
        let key = |s: &str| s.replace(',', "").to_lowercase();
        self.pool.iter().find(|(k, _)| key(k) == key(name)).map(|(_, o)| *o)
    }

    /// `{{#vardefine:<prefix>Observed|November 30, 2026}}` and `<prefix>Item1`,
    /// `<prefix>Item2`, ... up to the first missing one.
    fn parse_variables(&self, raw: &str, prefix: &str) -> WikiStock {
        let var = |name: &str| {
            let start = raw.find(&format!("{{{{#vardefine:{name}|"))? + name.len() + 14;
            Some(raw[start..].split("}}").next()?.trim())
        };
        let observed = var(&format!("{prefix}Observed"))
            .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%B %d, %Y").ok())
            .and_then(|d| d.and_hms_opt(0, 0, 0))
            .map(|d| d.and_utc());
        let offers = (1..)
            .map_while(|i| var(&format!("{prefix}Item{i}")))
            .filter_map(|name| self.find(name))
            .map(|offer| StockOffer { offer, costs: Vec::new() })
            .collect();
        WikiStock { observed, offers }
    }

    /// The Wares section: its `Updated <Month>, <day>` line (no year: the latest
    /// such day not after `now`) and the `{{OfferingsBox|pic|link|name|currency|cost|...
    /// |currency2=...|cost2=...}}` boxes from there to the end of its collapsible.
    fn parse_offerings_boxes(&self, raw: &str, now: DateTime<Utc>) -> WikiStock {
        let Some((_, wares)) = raw.split_once("Weekly Rotation - Updated") else { return WikiStock::default() };
        let wares = wares.split("{{PrettyCollapsible/End}}").next().unwrap_or(wares);
        let observed = wares.lines().next().and_then(|date| {
            let (month, day) = date.trim().split_once(',')?;
            let day = day.trim().trim_end_matches(|c: char| c.is_alphabetic());
            let on = |year: i32| chrono::NaiveDate::parse_from_str(&format!("{} {day}, {year}", month.trim()), "%B %d, %Y").ok();
            let date = on(now.year()).filter(|d| *d <= now.date_naive()).or_else(|| on(now.year() - 1))?;
            Some(date.and_hms_opt(0, 0, 0)?.and_utc())
        });
        let offers = wares
            .split("{{OfferingsBox|")
            .skip(1)
            .filter_map(|b| {
                let args: Vec<&str> = b.split("}}").next()?.split('|').map(str::trim).collect();
                let offer = self.find(args.get(2)?)?;
                let named = |k: &str| args.iter().find_map(|a| a.strip_prefix(k)?.strip_prefix('='));
                let amount = |s: &str| s.replace(',', "").parse::<u32>().ok();
                let costs = [(args.get(4).copied(), args.get(3).copied()), (named("cost2"), named("currency2"))]
                    .into_iter()
                    .filter_map(|(cost, currency)| Some((amount(cost?)?, currency?.to_string())))
                    .collect();
                Some(StockOffer { offer, costs })
            })
            .collect();
        WikiStock { observed, offers }
    }

    pub fn load(&self) -> crate::Result<WikiStock> {
        let text = json_cache::fetch_cached(self.cache_file, WIKI_OFFERINGS_TTL, || http::get_text(self.url))?;
        Ok(self.parse(&text, Utc::now()))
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
        let s = ACRITHIS.parse(raw, this_week());
        assert_eq!(s.observed, Some(monday(2026, 11, 30)));
        let offers: Vec<_> = s.offers.iter().map(|o| (o.offer.name, o.offer.price.map(|p| p.cost))).collect();
        assert_eq!(offers, [("Exilus Warframe Adapter", Some(20)), ("Forma Blueprint", Some(10)), ("10,000 Kuva", Some(10)), ("Shotgun Riven Mod", Some(15))]);
        assert!(s.is_current(this_week()));
        assert!(!s.is_current(this_week() + Duration::weeks(1)));
    }

    #[test]
    fn natahgasa_page_parses() {
        let raw = r#"===Wares===
;Weekly Rotation - Updated December, 21st
Resets every Monday 0:00 UTC
{{OfferingsBox|RivenCipher.png|Veiled Riven Cipher|Veiled Riven Cipher|Chips|10000|currency2=Hydraulystic Fluid|cost2=40}}
{{OfferingsBox|Made.png|Made Up|Made Up|Chips|5}}
{{OfferingsBox|Kuva.png|Kuva|5 X 20000 Kuva|Hydraulystic Fluid|40|currency2=Hive-Drowned Core|cost2=200}}
{{PrettyCollapsible/End}}
{{PrettyCollapsible|Previously-Offered Wares}}
{{OfferingsBox|RivenSplicer.png|Riven Splicer|Riven Splicer|Chips|1}}"#;
        let wednesday = Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap();
        let s = NATAHGASA.parse(raw, wednesday);
        assert_eq!(s.observed, Some(monday(2026, 12, 21)));
        assert!(s.is_current(wednesday));
        let offers: Vec<_> = s.offers.iter().map(|o| (o.offer.name, o.costs.clone())).collect();
        assert_eq!(offers, [
            ("Veiled Riven Cipher", vec![(10_000, "Chips".to_string()), (40, "Hydraulystic Fluid".to_string())]),
            ("5 X 20,000 Kuva", vec![(40, "Hydraulystic Fluid".to_string()), (200, "Hive-Drowned Core".to_string())]),
        ]);
        // A December date read in early January is last year's.
        let january = Utc.with_ymd_and_hms(2027, 1, 2, 0, 0, 0).unwrap();
        assert_eq!(NATAHGASA.parse(raw, january).observed, Some(monday(2026, 12, 21)));
    }

    #[test]
    fn sp_incursions_by_day() {
        let s = SpIncursions::parse("1736812800;SolNode128,SolNode709\n1736726400;SolNode27,ClanNode23\n");
        assert_eq!(s.today(Utc.timestamp_opt(1736726400 + 3600, 0).unwrap()), ["SolNode27", "ClanNode23"]);
        assert_eq!(s.today(Utc.timestamp_opt(1736812800, 0).unwrap()), ["SolNode128", "SolNode709"]);
        assert!(s.today(Utc.timestamp_opt(0, 0).unwrap()).is_empty());
    }
}
