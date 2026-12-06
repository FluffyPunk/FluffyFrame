//! What each syndicate sells for standing, and the facts about it the export
//! carries (new in FluffyFrame, no original): warframe-public-export-plus
//! `ExportSyndicates.json`, named through the item database and `dict.en.json`.
//!
//! The filler every syndicate stocks (sigils, team restores, relic packs,
//! Abyssal Beacons) is left out of the offers, so a list shows what makes the
//! syndicate worth ranking. Specters stay.

use std::collections::HashMap;

use serde_json::Value;

use super::item_database::{ItemDb, store_item_path};
use super::{http, json_cache};
use crate::config::constants::{PEP_BASE, PEP_TTL};
use crate::config::game_tables::title_case;

#[derive(Debug, Clone, PartialEq)]
pub struct SyndicateOffer {
    pub unique_name: String,
    pub name: String,
    /// Price in standing, or in `currency` when the syndicate sells for
    /// something else (Kahl's Stock, the Nightcap's Fergolyte).
    pub cost: u32,
    pub currency: Option<String>,
    /// Rank needed to buy it.
    pub rank: i32,
    /// A Warframe augment: (Warframe, ability).
    pub augment: Option<(String, String)>,
    /// The trader who sells it, for syndicates that have several (see `TRADERS`).
    pub trader: Option<&'static str>,
}

/// What sort of thing a trade-in is; trade-ins are listed in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TradeInKind {
    Medallions,
    Gems,
    Fish,
    Conservation,
    DebtBonds,
    Other,
}

impl TradeInKind {
    fn of(item: &str) -> Self {
        if item.contains("/Fish/") {
            Self::Fish
        } else if item.contains("/Gems/") {
            Self::Gems
        } else if item.contains("DebtToken") {
            Self::DebtBonds
        } else if item.contains("DogTag") {
            Self::Medallions
        } else {
            Self::Other
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Medallions => "Medallions",
            Self::Gems => "Gems",
            Self::Fish => "Fish",
            Self::Conservation => "Conservation",
            Self::DebtBonds => "Debt bonds",
            Self::Other => "Other",
        }
    }

    /// The three quality levels a trade-in of this kind is worth standing at,
    /// best last for fish (size) and first for conservation (capture).
    pub fn levels(self, tag: &str) -> Option<[&'static str; 3]> {
        match (self, tag) {
            (Self::Fish, "SolarisSyndicate") => Some(["Basic", "Adorned", "Magnificent"]),
            (Self::Fish, _) => Some(["Small", "Medium", "Large"]),
            (Self::Conservation, _) => Some(["Perfect", "Good", "Bad"]),
            _ => None,
        }
    }
}

/// An item a syndicate takes in exchange for standing: its medallions, and in
/// open worlds also gems, fish, conservation tags and the like.
#[derive(Debug, Clone, PartialEq)]
pub struct TradeIn {
    pub kind: TradeInKind,
    pub name: String,
    /// One value, or one per quality level (see `TradeInKind::levels`).
    pub standing: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rank {
    pub level: i32,
    pub title: String,
    /// What reaching this rank costs on top of the standing: (item, count).
    pub items: Vec<(String, u32)>,
    pub credits: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SyndicateInfo {
    /// Share of the standing earned here that each other syndicate also gets
    /// (0.5 ally, -0.5 opposed, -1 enemy), strongest friend first.
    pub alignments: Vec<(String, f32)>,
    /// Grouped by kind, in `TradeInKind` order.
    pub trade_ins: Vec<TradeIn>,
    /// Whether trade-ins count toward the daily standing cap.
    pub trade_ins_capped: bool,
    /// Ranks from the lowest; rank 0 has no entry.
    pub ranks: Vec<Rank>,
}

#[derive(Debug, Clone, Default)]
pub struct SyndicateOffers {
    by_tag: HashMap<String, Vec<SyndicateOffer>>,
    info: HashMap<String, SyndicateInfo>,
}

/// A trader's name and the path fragments of what they sell.
type TraderRule = (&'static str, &'static [&'static str]);

/// Syndicates whose offerings are split between several traders, and the path
/// fragments that put an item with each, tried in order. The export lists one
/// flat stock per syndicate, so this follows the traders' pages on the wiki;
/// an item no rule matches has no trader.
const TRADERS: &[(&str, &[TraderRule])] = &[
    (
        "CetusSyndicate",
        &[
            ("Hok", &["/Ostron/Melee/", "/MeleeTrees/", "/CosmeticEnhancers/", "ArmorPackOstron"]),
            ("Fisher Hai-Luk", &["Fish"]),
            ("Old Man Suumbaat", &["Mining", "/Prospecting/", "Gem", "/ShipDecos/", "Photobooth"]),
            ("Master Teasonai", &["/Conservation/", "/VoidBond/", "Disinfect"]),
        ],
    ),
    (
        "SolarisSyndicate",
        &[
            ("Rude Zuud", &["/SolarisUnited/", "/CosmeticEnhancers/", "ArmorPackSolaris"]),
            ("Legs", &["MoaPet", "/Recipes/Weapons/"]),
            ("Smokefinger", &["Mining", "/Prospecting/", "Gem", "/ShipDecos/", "Photobooth"]),
            ("The Business", &["Fish", "fish", "/Conservation/", "/VoidBond/", "RadarSentinel"]),
        ],
    ),
    (
        "EntratiSyndicate",
        &[
            ("Daughter", &["Fish"]),
            ("Otak", &["/Prospecting/"]),
            ("Son", &["/Conservation/", "/Pets/", "/ShipFeatureItems/", "/VoidBond/", "/KDrive/", "Photobooth"]),
            ("Father", &["/Weapons/", "/Mechs/", "/WarframeRecipes/", "/Mods/"]),
        ],
    ),
    (
        "ZarimanSyndicate",
        &[
            ("Cavalero", &["/Evolving/", "/CosmeticEnhancers/", "/WarframeSkins/", "ArcaneUnlocker"]),
            ("Hombask", &["/ShipDecos/", "/PhotoBooth/", "/TextureOverrides/", "Apartment", "/Skins/Sentinels/"]),
        ],
    ),
    (
        "HexSyndicate",
        &[
            ("Aoi", &["/SongItems/"]),
            ("Eleanor", &["/CosmeticEnhancers/", "ValenceAdapter"]),
            ("Amir", &["Cyte09", "TC2024AK47", "LasSilencedPistol", "TnBeltFedRifle", "/Arcade/", "/Minigames/"]),
            ("Quincy", &["/Skins/", "AvatarImagePixel", "/PhotoBooth/", "/DangerRoom/"]),
        ],
    ),
];

/// A fish and its standing by size, smallest first.
type Fish = (&'static str, [u32; 3]);
/// An animal's common, uncommon and rare variant (named as the game names
/// them) and its tags' standing: per variant, per capture quality.
type Animal = ([&'static str; 3], [[u32; 3]; 3]);

/// Fish traded for standing by size, from the wiki's Fishing page. The export
/// lists none for the Ostrons and only the largest size for Solaris United.
const FISH: &[(&str, &[Fish])] = &[
    (
        "CetusSyndicate",
        &[
            ("Charc Eel", [25, 35, 50]),
            ("Mawfish", [25, 35, 50]),
            ("Yogwun", [25, 35, 50]),
            ("Khut-Khut", [25, 35, 50]),
            ("Goopolla", [25, 35, 50]),
            ("Mortus Lungfish", [100, 125, 200]),
            ("Tralok", [100, 125, 200]),
            ("Sharrac", [100, 125, 200]),
            ("Karkina", [100, 125, 200]),
            ("Murkray", [500, 625, 1000]),
            ("Norg", [500, 625, 1000]),
            ("Cuthol", [500, 625, 1000]),
            ("Glappid", [1200, 1500, 2000]),
        ],
    ),
    (
        "SolarisSyndicate",
        &[
            ("Sapcaddy", [35, 45, 70]),
            ("Scrubber", [35, 45, 70]),
            ("Echowinder", [35, 45, 70]),
            ("Tink", [35, 45, 70]),
            ("Brickie", [35, 45, 70]),
            ("Eye-Eye", [45, 60, 100]),
            ("Mirewinder", [45, 60, 100]),
            ("Kriller", [45, 60, 100]),
            ("Recaster", [45, 60, 100]),
            ("Longwinder", [200, 300, 500]),
            ("Tromyzon", [200, 300, 500]),
            ("Charamote", [200, 300, 500]),
            ("Synathid", [600, 800, 1000]),
        ],
    ),
];

/// Conservation tags traded for standing: per animal, its common, uncommon and
/// rare variant, each by capture quality (perfect, good, bad). Variant names
/// are `dict.en.json`'s `<Animal>{Common,Uncommon,Rare}Name`. From the wiki's
/// Conservation page and the animals' own pages; the export has none of it.
const CONSERVATION: &[(&str, &[Animal])] = &[
    (
        "CetusSyndicate",
        &[
            (["Plains Kuaka", "Ashen Kuaka", "Ghost Kuaka"], [[400, 300, 200], [600, 450, 300], [1200, 900, 600]]),
            (["Common Condroc", "Rogue Condroc", "Emperor Condroc"], [[800, 600, 400], [1200, 900, 600], [1800, 1350, 900]]),
            (["Coastal Mergoo", "Woodland Mergoo", "Splendid Mergoo"], [[1200, 900, 600], [2400, 1800, 1200], [3600, 2700, 1800]]),
            (["Ostia Vasca Kavat", "Bau Vasca Kavat", "Nephil Vasca Kavat"], [[500, 375, 250], [1000, 750, 500], [1500, 1125, 750]]),
        ],
    ),
    (
        "SolarisSyndicate",
        &[
            (["Sunny Pobber", "Delicate Pobber", "Subterranean Pobber"], [[400, 300, 200], [600, 450, 300], [800, 600, 400]]),
            (["White-Breasted Virmink", "Dusky-Headed Virmink", "Red-Crested Virmink"], [[600, 450, 300], [800, 600, 400], [1000, 750, 500]]),
            (["Flossy Sawgaw", "Alpine Monitor Sawgaw", "Frogmouthed Sawgaw"], [[800, 600, 400], [1200, 900, 600], [1800, 1350, 900]]),
            (["Spotted Bolarola", "Black-Banded Bolarola", "Thorny Bolarola"], [[1000, 750, 500], [1500, 1125, 750], [2500, 1875, 1250]]),
            (["Dappled Horrasque", "Swimmer Horrasque", "Stormer Horrasque"], [[1200, 900, 600], [2400, 1800, 1200], [3600, 2700, 1800]]),
            (["Sentinel Stover", "Fuming Dax Stover", "Fire-Veined Stover"], [[1600, 1200, 800], [3200, 2400, 1600], [6400, 4800, 3200]]),
            (["Brindle Kubrodon", "Vallis Kubrodon", "Kubrodon Incarnadine"], [[2000, 1500, 1000], [4000, 3000, 2000], [8000, 6000, 4000]]),
        ],
    ),
];

/// Syndicates that sell for their own currency rather than standing, from
/// these `ExportVendors` manifests.
const VENDOR_STOCK: &[(&str, &str)] = &[
    ("/Lotus/Types/Game/VendorManifests/Kahl/ChipperVendorManifest", "KahlSyndicate"),
    ("/Lotus/Types/Game/VendorManifests/Solaris/NightcapVendorManifest", "NightcapJournalSyndicate"),
    ("/Lotus/Types/Game/VendorManifests/Solaris/NightcapCosmeticVendorManifest", "NightcapJournalSyndicate"),
];

fn trader(tag: &str, store_item: &str) -> Option<&'static str> {
    let (_, traders) = TRADERS.iter().find(|(t, _)| *t == tag)?;
    traders.iter().find(|(_, parts)| parts.iter().any(|p| store_item.contains(p))).map(|(name, _)| *name)
}

/// Generic stock found at every syndicate.
fn is_filler(store_item: &str) -> bool {
    ["/Skins/Sigils/", "/Consumables/Restoratives/", "ProjectionPack", "SyndicateCacheHunt"].iter().any(|p| store_item.contains(p))
}

/// The ability an augment changes, from its text ("Slash Dash Augment: ...").
pub fn augment_ability(description: &str) -> Option<&str> {
    let head = description.lines().next()?;
    let ability = head.split_once(" Augment:")?.0.trim();
    (!ability.is_empty()).then_some(ability)
}

fn parse_info(tag: &str, syndicate: &Value, db: &ItemDb, dict: &HashMap<String, String>) -> SyndicateInfo {
    let num = |v: &Value, key: &str| v.get(key).and_then(Value::as_u64).unwrap_or(0) as u32;
    let mut alignments: Vec<(String, f32)> = syndicate
        .get("alignments")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(tag, share)| Some((tag.clone(), share.as_f64()? as f32)))
        .collect();
    alignments.sort_by(|a, b| b.1.total_cmp(&a.1));
    let fish = FISH.iter().find(|(t, _)| *t == tag).map(|(_, rows)| *rows);
    let mut trade_ins: Vec<TradeIn> = syndicate
        .get("medallions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let item = m.get("itemType")?.as_str()?;
            let kind = TradeInKind::of(item);
            // Event medallions (Operation: Rathuum's "Rathuum Prisoner
            // Coordinates") are still accepted but can no longer be found;
            // fish with a full table below are listed from it.
            if item.contains("EventDogTag") || (kind == TradeInKind::Fish && fish.is_some()) {
                return None;
            }
            Some(TradeIn { kind, name: db.name(item), standing: vec![num(m, "standing")] })
        })
        .collect();
    trade_ins.extend(fish.into_iter().flatten().map(|(name, sizes)| TradeIn { kind: TradeInKind::Fish, name: (*name).into(), standing: sizes.to_vec() }));
    let animals = CONSERVATION.iter().find(|(t, _)| *t == tag).map(|(_, rows)| *rows);
    for (variants, standing) in animals.into_iter().flatten() {
        for (variant, quality) in variants.iter().zip(standing) {
            trade_ins.push(TradeIn { kind: TradeInKind::Conservation, name: (*variant).into(), standing: quality.to_vec() });
        }
    }
    trade_ins.sort_by_key(|t| t.kind);
    let mut ranks: Vec<Rank> = syndicate
        .get("titles")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|t| {
            let level = t.get("level")?.as_i64()? as i32;
            let title = dict.get(t.get("name")?.as_str()?)?;
            let sacrifice = t.get("sacrifice");
            let items = sacrifice
                .and_then(|s| s.get("items"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|i| Some((db.name(i.get("ItemType")?.as_str()?), num(i, "ItemCount"))))
                .collect();
            // Some titles are in capitals ("VISITOR").
            let title = if title.chars().any(char::is_lowercase) { title.clone() } else { title_case(title) };
            (level >= 1).then(|| Rank { level, title, items, credits: sacrifice.map_or(0, |s| num(s, "credits")) })
        })
        .collect();
    ranks.sort_by_key(|r| r.level);
    SyndicateInfo {
        alignments,
        trade_ins,
        trade_ins_capped: syndicate.get("medallionsCappedByDailyLimit").and_then(Value::as_bool).unwrap_or(false),
        ranks,
    }
}

impl SyndicateOffers {
    pub fn parse(root: &Value, vendors: &Value, db: &ItemDb, dict: &HashMap<String, String>) -> Self {
        let mut by_tag = HashMap::new();
        let mut info = HashMap::new();
        for (tag, syndicate) in root.as_object().into_iter().flatten() {
            info.insert(tag.clone(), parse_info(tag, syndicate, db, dict));
            let offers: Vec<SyndicateOffer> = syndicate
                .get("favours")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|f| {
                    let store = f.get("storeItem")?.as_str()?;
                    if is_filler(store) {
                        return None;
                    }
                    let unique = store_item_path(store);
                    let info = db.get(&unique);
                    let augment = info.filter(|i| i.unique_name.contains("/Powersuits/")).and_then(|i| {
                        Some((i.compat_name.clone()?, augment_ability(&i.description)?.to_string()))
                    });
                    Some(SyndicateOffer {
                        name: db.name(&unique),
                        trader: trader(tag, store),
                        unique_name: unique,
                        cost: f.get("standingCost").and_then(Value::as_u64).unwrap_or(0) as u32,
                        currency: None,
                        rank: f.get("requiredLevel").and_then(Value::as_i64).unwrap_or(0) as i32,
                        augment,
                    })
                })
                .collect();
            if !offers.is_empty() {
                by_tag.insert(tag.clone(), offers);
            }
        }
        for (manifest, tag) in VENDOR_STOCK {
            let items = vendors.get(*manifest).and_then(|v| v.get("items")).and_then(Value::as_array);
            let offers = by_tag.entry(tag.to_string()).or_default();
            offers.extend(items.into_iter().flatten().filter_map(|i| {
                let store = i.get("storeItem")?.as_str()?;
                let price = i.get("itemPrices")?.as_array()?.first()?;
                let unique = store_item_path(store);
                Some(SyndicateOffer {
                    name: db.name(&unique),
                    unique_name: unique,
                    cost: price.get("ItemCount")?.as_u64()? as u32,
                    currency: Some(db.name(price.get("ItemType")?.as_str()?)),
                    rank: i.get("syndicate").and_then(|s| s.get("minRank")).and_then(Value::as_i64).unwrap_or(0) as i32,
                    augment: None,
                    trader: None,
                })
            }));
        }
        by_tag.retain(|_, offers| !offers.is_empty());
        // The export doesn't keep a syndicate's stock in rank order.
        for offers in by_tag.values_mut() {
            offers.sort_by_key(|o| o.rank);
        }
        Self { by_tag, info }
    }

    pub fn load(db: &ItemDb) -> crate::Result<Self> {
        let get = |file: &str| -> crate::Result<Value> {
            let text = json_cache::fetch_cached(&format!("pep/{file}"), PEP_TTL, || http::get_text(&format!("{PEP_BASE}{file}")))?;
            Ok(serde_json::from_str(&text)?)
        };
        let dict: HashMap<String, String> = serde_json::from_value(get("dict.en.json")?)?;
        Ok(Self::parse(&get("ExportSyndicates.json")?, &get("ExportVendors.json")?, db, &dict))
    }

    /// A syndicate's offers by rank, then as the game lists them.
    pub fn for_tag(&self, tag: &str) -> &[SyndicateOffer] {
        self.by_tag.get(tag).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn info(&self, tag: &str) -> Option<&SyndicateInfo> {
        self.info.get(tag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filler_is_left_out() {
        let root = serde_json::json!({ "RedVeilSyndicate": { "favours": [
            { "storeItem": "/Lotus/StoreItems/Upgrades/Skins/Sigils/SyndicateSigilRedVeilA", "standingCost": 1000, "requiredLevel": 1 },
            { "storeItem": "/Lotus/StoreItems/Types/Restoratives/Consumable/ChargerBall", "standingCost": 2500, "requiredLevel": 1 },
            { "storeItem": "/Lotus/StoreItems/Types/BoosterPacks/RandomSyndicateProjectionPack", "standingCost": 20000, "requiredLevel": 2 },
            { "storeItem": "/Lotus/StoreItems/Types/Keys/SyndicateCacheHuntBaseKeyItem", "standingCost": 5000, "requiredLevel": 2 },
            { "storeItem": "/Lotus/Types/StoreItems/Consumables/Restoratives/SyndicateTeamAmmoTenPackBlueprint", "standingCost": 25000, "requiredLevel": 3 },
            { "storeItem": "/Lotus/StoreItems/Powersuits/Ember/FireBallAugmentCard", "standingCost": 25000, "requiredLevel": 5 }
        ] } });
        let offers = SyndicateOffers::parse(&root, &Value::Null, &ItemDb::default(), &HashMap::new());
        let names: Vec<_> = offers.for_tag("RedVeilSyndicate").iter().map(|o| o.unique_name.as_str()).collect();
        assert_eq!(names, ["/Lotus/Types/Restoratives/Consumable/ChargerBall", "/Lotus/Powersuits/Ember/FireBallAugmentCard"]);
        assert!(offers.for_tag("NewLokaSyndicate").is_empty());
    }

    #[test]
    fn ability_from_augment_text() {
        assert_eq!(augment_ability("Slash Dash Augment: Each enemy hit during Slash Dash..."), Some("Slash Dash"));
        assert_eq!(augment_ability("+30% Damage"), None);
    }

    #[test]
    fn offers_go_to_their_trader() {
        let at = |tag, path: &str| trader(tag, &format!("/Lotus/StoreItems/{path}"));
        assert_eq!(at("CetusSyndicate", "Weapons/Ostron/Melee/ModularMelee01/Tip/TipOneBlueprint"), Some("Hok"));
        assert_eq!(at("CetusSyndicate", "Types/Restoratives/Consumable/SpearFishingSpear"), Some("Fisher Hai-Luk"));
        // A gem glyph sits under Conservation but is the miner's.
        assert_eq!(at("CetusSyndicate", "Types/StoreItems/AvatarImages/Conservation/AvatarImageEidolonGem"), Some("Old Man Suumbaat"));
        assert_eq!(at("CetusSyndicate", "Types/StoreItems/AvatarImages/Conservation/AvatarImageEidolonCritter"), Some("Master Teasonai"));
        assert_eq!(at("SolarisSyndicate", "Types/Restoratives/Consumable/RobofishSpearB"), Some("The Business"));
        assert_eq!(at("SolarisSyndicate", "Types/Recipes/Weapons/SentinelTazronWeaponBlueprint"), Some("Legs"));
        assert_eq!(at("EntratiSyndicate", "Types/Restoratives/Consumable/InfestedFishingSpearA"), Some("Daughter"));
        assert_eq!(at("EntratiSyndicate", "Types/Recipes/WarframeRecipes/LavosBlueprint"), Some("Father"));
        assert_eq!(at("HexSyndicate", "Types/Items/SongItems/AliveAgainSongItem"), Some("Aoi"));
        assert_eq!(at("RedVeilSyndicate", "Powersuits/Ember/FireBallAugmentCard"), None);
    }

    #[test]
    fn reads_alignments_trade_ins_and_ranks() {
        let root = serde_json::json!({ "RedVeilSyndicate": {
            "alignments": { "ArbitersSyndicate": -1, "CephalonSudaSyndicate": -0.5, "SteelMeridianSyndicate": 0.5 },
            "medallions": [
                { "itemType": "/Lotus/Types/Items/SyndicateDogTags/RedVeilDogTag", "standing": 500 },
                { "itemType": "/Lotus/Types/Items/SyndicateDogTags/KelaEventDogTag", "standing": 10000 }
            ],
            "medallionsCappedByDailyLimit": false,
            "titles": [
                { "level": 2, "name": "/T2", "sacrifice": { "items": [{ "ItemCount": 2, "ItemType": "/Lotus/Types/Items/MiscItems/Neurode" }], "credits": 30000 } },
                { "level": 1, "name": "/T1" },
                { "level": -1, "name": "/TNeg1" }
            ]
        } });
        let dict = HashMap::from([("/T1".to_string(), "VISITOR".to_string()), ("/T2".to_string(), "Honored".to_string()), ("/TNeg1".to_string(), "None".to_string())]);
        let offers = SyndicateOffers::parse(&root, &Value::Null, &ItemDb::default(), &dict);
        let info = offers.info("RedVeilSyndicate").unwrap();
        let shares: Vec<_> = info.alignments.iter().map(|(t, s)| (t.as_str(), *s)).collect();
        assert_eq!(shares, [("SteelMeridianSyndicate", 0.5), ("CephalonSudaSyndicate", -0.5), ("ArbitersSyndicate", -1.0)]);
        assert_eq!(info.trade_ins, [TradeIn { kind: TradeInKind::Medallions, name: "Red Veil Dog Tag".into(), standing: vec![500] }]);
        assert!(!info.trade_ins_capped);
        let ranks: Vec<_> = info.ranks.iter().map(|r| (r.level, r.title.as_str(), r.items.len(), r.credits)).collect();
        assert_eq!(ranks, [(1, "Visitor", 0, 0), (2, "Honored", 1, 30_000)]);
    }

    #[test]
    fn open_world_trade_ins_come_from_the_tables() {
        let root = serde_json::json!({ "SolarisSyndicate": { "medallions": [
            { "itemType": "/Lotus/Types/Items/Fish/Solaris/FishParts/CorpusWarmCommonFishALargeItem", "standing": 50 },
            { "itemType": "/Lotus/Types/Items/Gems/Solaris/SolarisCommonGemAItem", "standing": 50 },
            { "itemType": "/Lotus/Types/Items/SyndicateDogTags/UniversalSyndicateDogTag", "standing": 1000 }
        ] } });
        let offers = SyndicateOffers::parse(&root, &Value::Null, &ItemDb::default(), &HashMap::new());
        let t = &offers.info("SolarisSyndicate").unwrap().trade_ins;
        let kinds: Vec<_> = t.iter().map(|t| t.kind).collect();
        assert!(kinds.is_sorted());
        assert_eq!(t[0].kind, TradeInKind::Medallions);
        // The export's lone large fish gives way to the full table.
        let fish: Vec<_> = t.iter().filter(|t| t.kind == TradeInKind::Fish).collect();
        assert_eq!(fish.len(), 13);
        assert_eq!(fish.iter().find(|f| f.name == "Synathid").unwrap().standing, [600, 800, 1000]);
        let kubrodon = t.iter().find(|t| t.name == "Kubrodon Incarnadine").unwrap();
        assert_eq!((kubrodon.kind, kubrodon.standing.as_slice()), (TradeInKind::Conservation, &[8000, 6000, 4000][..]));
    }

    #[test]
    fn kahl_sells_for_stock_by_rank() {
        let vendors = serde_json::json!({ "/Lotus/Types/Game/VendorManifests/Kahl/ChipperVendorManifest": { "items": [
            { "storeItem": "/Lotus/StoreItems/Types/Recipes/WarframeRecipes/StyanaxBlueprint", "itemPrices": [{ "ItemCount": 90, "ItemType": "/Lotus/Types/Items/MiscItems/KahlCreds" }], "syndicate": { "tag": "KahlSyndicate", "minRank": 3 } },
            { "storeItem": "/Lotus/StoreItems/Types/Recipes/Weapons/GrnSharbolaWeaponBlueprint", "itemPrices": [{ "ItemCount": 30, "ItemType": "/Lotus/Types/Items/MiscItems/KahlCreds" }], "syndicate": { "tag": "KahlSyndicate", "minRank": 1 } }
        ] } });
        let offers = SyndicateOffers::parse(&serde_json::json!({}), &vendors, &ItemDb::default(), &HashMap::new());
        let kahl: Vec<_> = offers.for_tag("KahlSyndicate").iter().map(|o| (o.rank, o.cost, o.currency.as_deref())).collect();
        assert_eq!(kahl, [(1, 30, Some("Kahl Creds")), (3, 90, Some("Kahl Creds"))]);
    }
}
