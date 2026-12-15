//! warframe.market item catalog (original: `services/wfmCatalog.ts`).
//!
//! v2 `/items` carries each item's `gameRef` (DE unique name), which is the join
//! between the inventory and the market.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::json_cache;
use super::wfm_client::{self, Api};
use crate::config::constants::{WFM_ASSETS, WFM_CATALOG_TTL};

const CACHE: &str = "wfm/items-v2.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogItem {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub game_ref: Option<String>,
    pub ducats: Option<u32>,
    pub max_rank: Option<u32>,
    pub tags: Vec<String>,
    pub thumb: Option<String>,
    /// Traded in batches: a listing must say how many units one trade moves (`perTrade`).
    #[serde(default)]
    pub bulk_tradable: bool,
}

impl CatalogItem {
    /// Pool shown by default: rank 0 for ranked items, intact for relics.
    pub fn default_variant(&self) -> super::wfm_stats_price::Variant {
        use super::wfm_stats_price::Variant;
        if self.tags.iter().any(|t| t == "relic") {
            Variant::Subtype("intact")
        } else if self.max_rank.is_some() {
            Variant::Rank(0)
        } else {
            Variant::Base
        }
    }

    pub fn thumb_url(&self) -> Option<String> {
        self.thumb.as_ref().map(|t| format!("{WFM_ASSETS}{t}"))
    }
    pub fn market_url(&self) -> String {
        format!("https://warframe.market/items/{}", self.slug)
    }
    pub fn is_set(&self) -> bool {
        self.slug.ends_with("_set")
    }
}

#[derive(Default)]
pub struct Catalog {
    pub items: Vec<CatalogItem>,
    by_game_ref: HashMap<String, usize>,
    by_slug: HashMap<String, usize>,
    by_name: HashMap<String, usize>,
}

impl Catalog {
    pub fn from_items(items: Vec<CatalogItem>) -> Self {
        let mut c = Catalog { items, ..Default::default() };
        for (i, item) in c.items.iter().enumerate() {
            if let Some(r) = &item.game_ref {
                c.by_game_ref.insert(r.to_lowercase(), i);
            }
            c.by_slug.insert(item.slug.clone(), i);
            c.by_name.insert(item.name.to_lowercase(), i);
        }
        c
    }

    pub fn by_game_ref(&self, unique: &str) -> Option<&CatalogItem> {
        self.by_game_ref.get(&unique.to_lowercase()).map(|&i| &self.items[i])
    }
    pub fn by_slug(&self, slug: &str) -> Option<&CatalogItem> {
        self.by_slug.get(slug).map(|&i| &self.items[i])
    }
    pub fn by_name(&self, name: &str) -> Option<&CatalogItem> {
        self.by_name.get(&name.trim().to_lowercase()).map(|&i| &self.items[i])
    }

    /// The item a trade dialog names: by its English name, or by its name in the
    /// game's language (`local`: lowercase name → DE unique name, empty for
    /// English). A trailing "(…)" or "[…]" (a rank or refinement the dialog may
    /// add) is tried off too.
    pub fn by_trade_name(&self, name: &str, local: &HashMap<String, String>) -> Option<&CatalogItem> {
        let find = |n: &str| self.by_name(n).or_else(|| self.by_game_ref(local.get(&n.trim().to_lowercase())?));
        find(name).or_else(|| find(without_trailing_tag(name)?))
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Items whose name, or its `shown` form (the interface language's), contains `query`.
    pub fn search(&self, query: &str, limit: usize, shown: impl Fn(&str) -> String) -> Vec<&CatalogItem> {
        let q = query.trim().to_lowercase();
        if q.len() < 2 {
            return Vec::new();
        }
        let mut hits: Vec<(&CatalogItem, bool)> = self
            .items
            .iter()
            .filter_map(|i| {
                let names = [i.name.to_lowercase(), shown(&i.name).to_lowercase()];
                names.iter().any(|n| n.contains(&q)).then(|| (i, names.iter().any(|n| n.starts_with(&q))))
            })
            .collect();
        hits.sort_by_key(|(i, prefix)| (!prefix, i.name.len()));
        hits.into_iter().map(|(i, _)| i).take(limit).collect()
    }
}

fn normalise(v: &Value) -> Option<CatalogItem> {
    let en = v.pointer("/i18n/en");
    Some(CatalogItem {
        id: v.get("id")?.as_str()?.to_string(),
        slug: v.get("slug")?.as_str()?.to_string(),
        name: en.and_then(|e| e.get("name")).and_then(Value::as_str)?.to_string(),
        game_ref: v.get("gameRef").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string),
        ducats: v.get("ducats").and_then(Value::as_u64).map(|n| n as u32),
        max_rank: v.get("maxRank").and_then(Value::as_u64).map(|n| n as u32),
        tags: v
            .get("tags")
            .and_then(Value::as_array)
            .map(|t| t.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default(),
        thumb: en.and_then(|e| e.get("thumb")).and_then(Value::as_str).map(str::to_string),
        bulk_tradable: v.get("bulkTradable").and_then(Value::as_bool).unwrap_or(false),
    })
}

pub fn parse(text: &str) -> crate::Result<Catalog> {
    let value: Value = serde_json::from_str(text)?;
    let data = wfm_client::unwrap_v2(value)?;
    let items: Vec<CatalogItem> = data
        .as_array()
        .map(|a| a.iter().filter_map(normalise).collect())
        .unwrap_or_default();
    anyhow::ensure!(!items.is_empty(), "warframe.market catalog is empty");
    Ok(Catalog::from_items(items))
}

/// The game's trading tax on one of the item, in credits. Only the item's own
/// record has it (v2 `/item/{slug}`), not the item list the catalog is built from.
pub fn trading_tax(slug: &str) -> crate::Result<Option<u32>> {
    let data = wfm_client::unwrap_v2(wfm_client::get(Api::V2, &format!("/item/{slug}"))?)?;
    Ok(data.get("tradingTax").and_then(Value::as_u64).map(|n| n as u32))
}

/// An item of a set, as v2 `/item/{slug}/set` lists it: the set itself (`root`)
/// or one of its parts, with how many of it one set needs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetMember {
    pub id: String,
    pub root: bool,
    pub quantity: u32,
}

/// The set the item belongs to, the set itself included; just the item when it
/// isn't part of one. A set's makeup doesn't change, so it is cached like the catalog.
pub fn item_set(slug: &str) -> crate::Result<Vec<SetMember>> {
    let text = json_cache::fetch_cached(&format!("wfm/set-{slug}.json"), WFM_CATALOG_TTL, || {
        let data = wfm_client::unwrap_v2(wfm_client::get(Api::V2, &format!("/item/{slug}/set"))?)?;
        Ok(serde_json::to_string(&set_members(&data))?)
    })?;
    Ok(serde_json::from_str(&text)?)
}

fn set_members(data: &Value) -> Vec<SetMember> {
    data.get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| {
            Some(SetMember {
                id: item.get("id")?.as_str()?.to_string(),
                root: item.get("setRoot").and_then(Value::as_bool).unwrap_or(false),
                quantity: item.get("quantityInSet").and_then(Value::as_u64).unwrap_or(1).max(1) as u32,
            })
        })
        .collect()
}

/// A trade dialog name without the "(…)" or "[…]" it may end in (a rank or
/// refinement); `None` when it ends in neither.
pub fn without_trailing_tag(name: &str) -> Option<&str> {
    let n = name.trim_end();
    let (base, _) = n.strip_suffix(')').and_then(|b| b.rsplit_once('(')).or_else(|| n.strip_suffix(']')?.rsplit_once('['))?;
    Some(base.trim_end())
}

pub fn load() -> crate::Result<Catalog> {
    let text = json_cache::fetch_cached(CACHE, WFM_CATALOG_TTL, || {
        Ok(wfm_client::get(Api::V2, "/items")?.to_string())
    })?;
    parse(&text)
}

/// Item names in `language` (warframe.market's code), by DE unique name:
/// what the game shows in that language. Only the names are cached.
pub fn localized_names(language: &str) -> crate::Result<HashMap<String, String>> {
    let text = json_cache::fetch_cached(&format!("wfm/names-{language}.json"), WFM_CATALOG_TTL, || {
        let items = wfm_client::unwrap_v2(wfm_client::get_in(Api::V2, "/items", language)?)?;
        Ok(serde_json::to_string(&names_in(&items, language))?)
    })?;
    Ok(serde_json::from_str(&text)?)
}

fn names_in(items: &Value, language: &str) -> HashMap<String, String> {
    items
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let name = item.pointer(&format!("/i18n/{language}/name"))?.as_str()?;
            Some((item.get("gameRef")?.as_str()?.to_string(), name.to_string()))
        })
        .collect()
}

#[cfg(test)]
mod localized_tests {
    use super::*;

    #[test]
    fn reads_bulk_tradable() {
        let item = |extra: &str| {
            let v: Value = serde_json::from_str(&format!(r#"{{"id":"1","slug":"a","i18n":{{"en":{{"name":"A"}}}}{extra}}}"#)).unwrap();
            normalise(&v).unwrap().bulk_tradable
        };
        assert!(item(r#","bulkTradable":true"#));
        assert!(!item(""));
    }

    #[test]
    fn names_by_game_ref() {
        let items = serde_json::json!([
            {"gameRef": "/Lotus/Types/Recipes/Weapons/WeaponParts/PrimeDaikyuGrip", "i18n": {"en": {"name": "Daikyu Prime Grip"}, "de": {"name": "Daikyu Prime: Griff"}}},
            {"gameRef": "/Lotus/Untranslated", "i18n": {"en": {"name": "Only English"}}}
        ]);
        let names = names_in(&items, "de");
        assert_eq!(names.len(), 1);
        assert_eq!(names["/Lotus/Types/Recipes/Weapons/WeaponParts/PrimeDaikyuGrip"], "Daikyu Prime: Griff");
    }

    #[test]
    fn reads_a_set() {
        let data: Value = serde_json::from_str(
            r#"{"id":"p1","items":[
                {"id":"s","slug":"xaku_prime_set","setRoot":true,"setParts":["p1","p2"]},
                {"id":"p1","slug":"xaku_prime_blueprint","setRoot":false,"quantityInSet":1},
                {"id":"p2","slug":"akstiletto_prime_barrel","quantityInSet":2}]}"#,
        )
        .unwrap();
        let member = |id: &str, root, quantity| SetMember { id: id.into(), root, quantity };
        assert_eq!(set_members(&data), vec![member("s", true, 1), member("p1", false, 1), member("p2", false, 2)]);
    }

    #[test]
    fn finds_traded_items() {
        let item = |id: &str, name: &str, game_ref: &str| CatalogItem {
            id: id.into(),
            slug: id.into(),
            name: name.into(),
            game_ref: Some(game_ref.into()),
            ducats: None,
            max_rank: None,
            tags: Vec::new(),
            thumb: None,
            bulk_tradable: false,
        };
        let catalog = Catalog::from_items(vec![
            item("grip", "Daikyu Prime Grip", "/Lotus/Grip"),
            item("relic", "Lith A1 Relic", "/Lotus/Projections/A1"),
            item("mod", "Serration", "/Lotus/Serration"),
        ]);
        let german: HashMap<String, String> = [("daikyu prime: griff".to_string(), "/Lotus/Grip".to_string())].into();
        let found = |name: &str, local: &HashMap<String, String>| catalog.by_trade_name(name, local).map(|i| i.id.as_str());
        assert_eq!(found("Daikyu Prime Grip", &HashMap::new()), Some("grip"));
        assert_eq!(found("Daikyu Prime: Griff", &german), Some("grip"));
        assert_eq!(found("Lith A1 Relic [Radiant]", &HashMap::new()), Some("relic"));
        assert_eq!(found("Serration (Rank 10)", &HashMap::new()), Some("mod"));
        assert_eq!(found("Unknown Thing", &german), None);
    }
}
