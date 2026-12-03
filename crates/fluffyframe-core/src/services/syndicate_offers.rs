//! What each syndicate sells for standing (new in FluffyFrame, no original):
//! warframe-public-export-plus `ExportSyndicates.json` (`favours`), named
//! through the item database.
//!
//! The filler every syndicate stocks (sigils, team restores, relic packs,
//! Abyssal Beacons) is left out, so a list shows what makes the syndicate worth
//! ranking. Specters stay.

use std::collections::HashMap;

use serde_json::Value;

use super::item_database::{ItemDb, store_item_path};
use super::{http, json_cache};
use crate::config::constants::{PEP_BASE, PEP_TTL};

#[derive(Debug, Clone, PartialEq)]
pub struct SyndicateOffer {
    pub unique_name: String,
    pub name: String,
    pub standing: u32,
    /// Rank needed to buy it.
    pub rank: i32,
    /// A Warframe augment: (Warframe, ability).
    pub augment: Option<(String, String)>,
}

#[derive(Debug, Clone, Default)]
pub struct SyndicateOffers {
    by_tag: HashMap<String, Vec<SyndicateOffer>>,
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

impl SyndicateOffers {
    pub fn parse(root: &Value, db: &ItemDb) -> Self {
        let mut by_tag = HashMap::new();
        for (tag, syndicate) in root.as_object().into_iter().flatten() {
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
                        unique_name: unique,
                        standing: f.get("standingCost").and_then(Value::as_u64).unwrap_or(0) as u32,
                        rank: f.get("requiredLevel").and_then(Value::as_i64).unwrap_or(0) as i32,
                        augment,
                    })
                })
                .collect();
            if !offers.is_empty() {
                by_tag.insert(tag.clone(), offers);
            }
        }
        Self { by_tag }
    }

    pub fn load(db: &ItemDb) -> crate::Result<Self> {
        let text = json_cache::fetch_cached("pep/ExportSyndicates.json", PEP_TTL, || http::get_text(&format!("{PEP_BASE}ExportSyndicates.json")))?;
        Ok(Self::parse(&serde_json::from_str(&text)?, db))
    }

    /// A syndicate's offers in the game's order (by rank, then as listed).
    pub fn for_tag(&self, tag: &str) -> &[SyndicateOffer] {
        self.by_tag.get(tag).map(Vec::as_slice).unwrap_or(&[])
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
        let offers = SyndicateOffers::parse(&root, &ItemDb::default());
        let names: Vec<_> = offers.for_tag("RedVeilSyndicate").iter().map(|o| o.unique_name.as_str()).collect();
        assert_eq!(names, ["/Lotus/Types/Restoratives/Consumable/ChargerBall", "/Lotus/Powersuits/Ember/FireBallAugmentCard"]);
        assert!(offers.for_tag("NewLokaSyndicate").is_empty());
    }

    #[test]
    fn ability_from_augment_text() {
        assert_eq!(augment_ability("Slash Dash Augment: Each enemy hit during Slash Dash..."), Some("Slash Dash"));
        assert_eq!(augment_ability("+30% Damage"), None);
    }
}
