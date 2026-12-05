//! English names and icons for store items DE's public export leaves unnamed (new in
//! FluffyFrame, no original): boosters, booster packs, bundles and Endo
//! bundles, from warframe-public-export-plus. The 1999 calendar's rewards are
//! mostly these.
//!
//! Keys go through [`store_item_path`] like every path the world state hands
//! out, so lookups match however the store path was spelled.

use std::collections::HashMap;

use serde_json::Value;

use super::item_database::{sanitize_name, store_item_path};
use super::{http, json_cache};
use crate::config::constants::{BROWSE_WF_IMAGE_BASE, PEP_BASE, PEP_TTL};

#[derive(Debug, Clone, Default)]
pub struct StoreNames {
    /// Name and icon URL by store path.
    names: HashMap<String, (String, Option<String>)>,
}

/// "6000" → "6,000".
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

impl StoreNames {
    /// `exports`: (file, its parsed JSON) for ExportBoosters, ExportBoosterPacks,
    /// ExportBundles and ExportFusionBundles; `dict`: PEP's English text.
    pub fn parse(dict: &HashMap<String, String>, exports: &[(&str, Value)]) -> Self {
        let mut names = HashMap::new();
        for (file, export) in exports {
            for (path, entry) in export.as_object().into_iter().flatten() {
                let name = match (*file, entry.get("fusionPoints").and_then(Value::as_u64)) {
                    ("ExportFusionBundles.json", Some(points)) => format!("{} Endo", grouped(points)),
                    _ => match entry.get("name").and_then(Value::as_str).and_then(|k| dict.get(k)) {
                        Some(n) => sanitize_name(n),
                        None => continue,
                    },
                };
                let icon = entry.get("icon").and_then(Value::as_str).map(|i| format!("{BROWSE_WF_IMAGE_BASE}{i}"));
                names.insert(store_item_path(path), (name, icon));
            }
        }
        Self { names }
    }

    pub fn load() -> crate::Result<Self> {
        let get = |file: &str| -> crate::Result<Value> {
            let text = json_cache::fetch_cached(&format!("pep/{file}"), PEP_TTL, || http::get_text(&format!("{PEP_BASE}{file}")))?;
            Ok(serde_json::from_str(&text)?)
        };
        let dict: HashMap<String, String> = serde_json::from_value(get("dict.en.json")?)?;
        let files = ["ExportBoosters.json", "ExportBoosterPacks.json", "ExportBundles.json", "ExportFusionBundles.json"];
        let exports = files.iter().map(|f| Ok((*f, get(f)?))).collect::<crate::Result<Vec<_>>>()?;
        Ok(Self::parse(&dict, &exports))
    }

    /// The item's name and icon URL, if it's one of these.
    pub fn get(&self, unique: &str) -> Option<&(String, Option<String>)> {
        self.names.get(&store_item_path(unique))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_calendar_rewards() {
        let dict: HashMap<String, String> = [
            ("/L/AffinityBooster3Day", "3 Day Affinity Booster"),
            ("/L/ArtifactPackDouble", "Arcane Enhancements: Double Pack"),
            ("/L/KuvaSmall", "2000 x Kuva"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let exports = [
            ("ExportBundles.json", serde_json::json!({ "/Lotus/Types/StoreItems/Boosters/AffinityBooster3DayStoreItem": { "name": "/L/AffinityBooster3Day" } })),
            ("ExportBoosterPacks.json", serde_json::json!({ "/Lotus/Types/BoosterPacks/CalendarMajorArtifactPack": { "name": "/L/ArtifactPackDouble" } })),
            ("ExportBundles.json", serde_json::json!({ "/Lotus/Types/StoreItems/Packages/Calendar/CalendarKuvaBundleSmall": { "name": "/L/KuvaSmall", "icon": "/Lotus/Interface/Icons/StoreIcons/Currency/Kuva.png" } })),
            ("ExportFusionBundles.json", serde_json::json!({ "/Lotus/Upgrades/Mods/FusionBundles/CircuitSilverSteelPathFusionBundle": { "name": "/L/Fusion", "fusionPoints": 6000 } })),
        ];
        let n = StoreNames::parse(&dict, &exports);
        // Paths as the world state spells them (store prefix kept or not).
        assert_eq!(n.get("/Lotus/StoreItems/Types/BoosterPacks/CalendarMajorArtifactPack").map(|(name, _)| name.as_str()), Some("Arcane Enhancements: Double Pack"));
        assert_eq!(n.get("/Lotus/Types/StoreItems/Packages/Calendar/CalendarKuvaBundleSmall").map(|(name, _)| name.as_str()), Some("2000 x Kuva"));
        assert_eq!(n.get("/Lotus/StoreItems/Upgrades/Mods/FusionBundles/CircuitSilverSteelPathFusionBundle").map(|(name, _)| name.as_str()), Some("6,000 Endo"));
        assert_eq!(n.get("/Lotus/Types/StoreItems/Boosters/AffinityBooster3DayStoreItem").map(|(name, _)| name.as_str()), Some("3 Day Affinity Booster"));
        assert_eq!(n.get("/Lotus/Types/Items/MiscItems/Kuva"), None);
        let (_, icon) = n.get("/Lotus/Types/StoreItems/Packages/Calendar/CalendarKuvaBundleSmall").unwrap();
        assert_eq!(icon.as_deref(), Some("https://browse.wf/Lotus/Interface/Icons/StoreIcons/Currency/Kuva.png"));
    }
}
