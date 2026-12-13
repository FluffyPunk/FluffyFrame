//! World state text in the interface language, from WFCD's API (api.warframestat.us,
//! which serves warframe-worldstate-data per language), cached on disk (no original:
//! WFHelper shows game text in English).
//!
//! The core keeps its English labels: settings, schedules and checklist ticks are
//! keyed by them. This builds the table the interface translates them with. For
//! each game id WFCD names (a node, a mission type, a sortie modifier…), the
//! English label the core gives that id maps to WFCD's text for it in the chosen
//! language, so labels the core spells its own way ("Arena", where WFCD's English
//! says "Rathuum") still match. Text the core takes from the game as is (item
//! names, Steel Path offers, planets) matches on WFCD's own English. Archon shard
//! upgrade paths map straight to the stat they grant.

use std::collections::HashMap;

use serde_json::Value;

use super::item_database::ItemDb;
use super::world_state::{enum_tail, modifier_name, prettify_challenge};
use super::{http, json_cache};
use crate::config::constants::{WFCD_API_BASE, WFCD_API_TTL};
use crate::config::game_tables;

/// English label (or upgrade path) → text in one language.
pub type GameText = HashMap<String, String>;

/// Parsed API responses of one language, by endpoint.
type Files = HashMap<&'static str, Value>;

/// The endpoints with text the app shows; the rest name things it doesn't
/// (Conclave challenges, synthesis targets, tutorials).
const ENDPOINTS: [&str; 10] = [
    "missionTypes",
    "solNodes",
    "factions",
    "syndicates",
    "fissureModifiers",
    "sortie",
    "archonShards",
    "languages",
    "steelPath",
    "arcanes",
];

/// The API's language for an interface language. None for English (the source),
/// for Japanese (WFCD has none) and for Traditional Chinese: WFCD's `zh` is mostly
/// Simplified.
pub fn api_language(code: &str) -> Option<&'static str> {
    Some(match code {
        "uk" => "uk",
        "de" => "de",
        "es" => "es",
        "fr" => "fr",
        "it" => "it",
        "ko" => "ko",
        "pl" => "pl",
        "pt" => "pt",
        "ru" => "ru",
        "tr" => "tr",
        "zh-Hans" => "zh",
        _ => return None,
    })
}

/// One endpoint in one language, from the disk cache while it's under a week old,
/// else from the API (falling back to an older copy when that fails); Null when
/// neither has it, so one missing endpoint costs only its own text.
fn fetch(endpoint: &str, language: &str) -> Value {
    let url = format!("{WFCD_API_BASE}{endpoint}/?language={language}");
    let text = json_cache::fetch_cached(&format!("wfcd-api/{language}/{endpoint}.json"), WFCD_API_TTL, || http::get_text(&url));
    match text.and_then(|t| Ok(serde_json::from_str(&t)?)) {
        Ok(v) => v,
        Err(e) => {
            log::warn!("WFCD API {endpoint} ({language}): {e:#}");
            Value::Null
        }
    }
}

/// The game text for interface language `code`; None when WFCD has no text in it.
pub fn load(code: &str, db: &ItemDb) -> Option<GameText> {
    let language = api_language(code)?;
    let en: Files = ENDPOINTS.iter().map(|e| (*e, fetch(e, "en"))).collect();
    let local: Files = ENDPOINTS.iter().map(|e| (*e, fetch(e, language))).collect();
    Some(build(&en, &local, db))
}

/// Archimedea modifier tag → (English name, English description).
pub type ModifierText = HashMap<String, (String, String)>;

/// Archimedea modifiers' English names and descriptions from WFCD's `languages`
/// (the game text table translates both); empty when the API and cache both fail.
pub fn modifier_text() -> ModifierText {
    let Value::Object(map) = fetch("languages", "en") else { return ModifierText::new() };
    map.iter()
        .filter(|(id, _)| !id.starts_with('/'))
        .filter_map(|(id, v)| Some((id.clone(), (text(Some(v), "value")?.to_string(), text(Some(v), "desc")?.to_string()))))
        .collect()
}

/// `field` of an entry, or the entry itself when it's a bare string.
fn text<'a>(v: Option<&'a Value>, field: &str) -> Option<&'a str> {
    let v = v?;
    v.as_str().or_else(|| v.get(field)?.as_str()).map(str::trim)
}

/// Adds `key` → `local` unless WFCD left the text in English (`local` equals
/// its English `en`) or an earlier, more specific entry has the key.
fn put(out: &mut GameText, key: String, en: Option<&str>, local: Option<&str>) {
    if let Some(local) = local.filter(|l| !l.is_empty() && Some(*l) != en)
        && !key.is_empty()
    {
        out.entry(key).or_insert_with(|| local.to_string());
    }
}

/// "Galatea (Neptune)" → ("Galatea", "Neptune").
fn split_node(label: &str) -> Option<(&str, &str)> {
    label.strip_suffix(')')?.rsplit_once(" (")
}

/// Every pair of strings at the same place in the English and local files.
fn walk(out: &mut GameText, en: &Value, local: &Value) {
    match (en, local) {
        (Value::String(e), Value::String(l)) => put(out, e.trim().to_string(), Some(e.trim()), Some(l.trim())),
        (Value::Object(e), Value::Object(l)) => e.iter().for_each(|(k, ev)| {
            if let Some(lv) = l.get(k) {
                walk(out, ev, lv);
            }
        }),
        (Value::Array(e), Value::Array(l)) => e.iter().zip(l).for_each(|(ev, lv)| walk(out, ev, lv)),
        _ => {}
    }
}

/// Each id of a file (or of one of its sections), with its English and local entries.
fn entries<'a>(en: &'a Files, lang: &'a Files, file: &str, section: Option<&str>) -> Vec<(String, &'a Value, Option<&'a Value>)> {
    let pick = |v: Option<&'a Value>| section.map_or(v, |s| v.and_then(|v| v.get(s))).and_then(Value::as_object);
    let local = pick(lang.get(file));
    pick(en.get(file)).map(|m| m.iter().map(|(id, e)| (id.clone(), e, local.and_then(|l| l.get(id)))).collect()).unwrap_or_default()
}

fn build(en: &Files, lang: &Files, db: &ItemDb) -> GameText {
    let mut out = GameText::new();
    let null = Value::Null;
    let entries = |file, section| entries(en, lang, file, section);

    // Ids the core labels its own way: keyed by that label.
    for (id, e, l) in entries("missionTypes", None) {
        put(&mut out, game_tables::mission_type_label(&id), text(Some(e), "value"), text(l, "value"));
    }
    for (id, e, l) in entries("factions", None) {
        put(&mut out, game_tables::faction_label(&id), text(Some(e), "value"), text(l, "value"));
    }
    for (id, e, l) in entries("syndicates", None) {
        put(&mut out, game_tables::syndicate_label(&id), text(Some(e), "name"), text(l, "name"));
    }
    for (id, e, l) in entries("fissureModifiers", None) {
        if let Some(tier) = game_tables::void_tier(&id) {
            put(&mut out, tier.to_string(), text(Some(e), "value"), text(l, "value"));
        }
    }
    for (id, e, l) in entries("sortie", Some("bosses")) {
        put(&mut out, enum_tail(&id, "SORTIE_BOSS_"), text(Some(e), "name"), text(l, "name"));
    }
    for (id, e, l) in entries("sortie", Some("modifierTypes")) {
        put(&mut out, enum_tail(&id, "SORTIE_MODIFIER_"), text(Some(e), "value"), text(l, "value"));
    }
    for (id, e, l) in entries("solNodes", None) {
        let (en_label, local) = (text(Some(e), "value"), text(l, "value"));
        put(&mut out, db.node_label(&id), en_label, local);
        if id.ends_with("HUB") {
            put(&mut out, game_tables::hub_label(&id), en_label, local);
        }
        // Planets and node names on their own: drop locations and arbitration
        // tags show planets so, seeded bounties node names.
        if let (Some((en_name, en_planet)), Some((name, planet))) = (en_label.and_then(split_node), local.and_then(split_node)) {
            put(&mut out, en_planet.to_string(), Some(en_planet), Some(planet));
            put(&mut out, en_name.to_string(), Some(en_name), Some(name));
        }
    }
    for (id, e, l) in entries("languages", None) {
        let key = if !id.starts_with('/') {
            // Archimedea deviations, risks and personal modifiers.
            modifier_name(&id)
        } else if id.starts_with("/Lotus/Types/Challenges/Seasons/") {
            // Nightwave acts.
            prettify_challenge(&id).0
        } else {
            continue;
        };
        put(&mut out, key, text(Some(e), "value"), text(l, "value"));
    }
    for (_, e, l) in entries("archonShards", None) {
        let local = l.and_then(|l| l.get("upgradeTypes")).and_then(Value::as_object);
        for (path, u) in e.get("upgradeTypes").and_then(Value::as_object).into_iter().flatten() {
            put(&mut out, path.clone(), text(Some(u), "value"), text(local.and_then(|m| m.get(path)), "value"));
        }
    }

    // The rest by WFCD's own English: item names, shard colours, planets, offers.
    for endpoint in ENDPOINTS {
        walk(&mut out, en.get(endpoint).unwrap_or(&null), lang.get(endpoint).unwrap_or(&null));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn files(pairs: &[(&'static str, Value)]) -> Files {
        pairs.iter().cloned().collect()
    }

    #[test]
    fn keys_follow_the_core_labels() {
        let en = files(&[
            ("missionTypes", json!({"MT_ARENA": {"value": "Rathuum"}, "MT_SURVIVAL": {"value": "Survival"}})),
            ("sortie", json!({"bosses": {"SORTIE_BOSS_BOREAL": {"name": "Archon Boreal"}}, "modifierTypes": {"SORTIE_MODIFIER_LOW_ENERGY": "Energy Reduction"}})),
            ("languages", json!({
                "AbilityLockout": {"value": "Powerless"},
                "/Lotus/Types/Challenges/Seasons/Daily/SeasonDailyAimGlide": {"value": "Glider"},
                "/lotus/storeitems/types/items/foo": {"value": "Forma"},
            })),
            ("archonShards", json!({"ACC_BLUE": {"value": "Azure", "upgradeTypes": {"/Lotus/Upgrades/X": {"value": "+150 Health"}}}})),
            ("fissureModifiers", json!({"VoidT1": {"value": "Lith"}})),
            ("solNodes", json!({"SolNode1": {"value": "Galatea (Neptune)", "type": "Capture"}})),
        ]);
        let uk = files(&[
            ("missionTypes", json!({"MT_ARENA": {"value": "Ратум"}, "MT_SURVIVAL": {"value": "Survival"}})),
            ("sortie", json!({"bosses": {"SORTIE_BOSS_BOREAL": {"name": "Архонт Бореаль"}}, "modifierTypes": {"SORTIE_MODIFIER_LOW_ENERGY": "Зменшення енергії"}})),
            ("languages", json!({
                "AbilityLockout": {"value": "Безсилля"},
                "/Lotus/Types/Challenges/Seasons/Daily/SeasonDailyAimGlide": {"value": "Планер"},
                "/lotus/storeitems/types/items/foo": {"value": "Форма"},
            })),
            ("archonShards", json!({"ACC_BLUE": {"value": "Блакитний", "upgradeTypes": {"/Lotus/Upgrades/X": {"value": "+150 до здоров’я"}}}})),
            ("fissureModifiers", json!({"VoidT1": {"value": "Літ"}})),
            ("solNodes", json!({"SolNode1": {"value": "Галатея (Нептун)", "type": "Захоплення"}})),
        ]);
        let t = build(&en, &uk, &ItemDb::default());
        let get = |k: &str| t.get(k).map(String::as_str);
        assert_eq!(get("Arena"), Some("Ратум"));
        assert_eq!(get("Survival"), None, "left in English by WFCD");
        assert_eq!(get("Boreal"), Some("Архонт Бореаль"));
        assert_eq!(get("Low Energy"), Some("Зменшення енергії"));
        assert_eq!(get("Ability Lockout"), Some("Безсилля"));
        assert_eq!(get("Aim Glide"), Some("Планер"));
        assert_eq!(get("Forma"), Some("Форма"));
        assert_eq!(get("Azure"), Some("Блакитний"));
        assert_eq!(get("/Lotus/Upgrades/X"), Some("+150 до здоров’я"));
        assert_eq!(get("Lith"), Some("Літ"));
        assert_eq!(get("Galatea (Neptune)"), Some("Галатея (Нептун)"));
        assert_eq!(get("Neptune"), Some("Нептун"));
        assert_eq!(get("Galatea"), Some("Галатея"));
        assert_eq!(get("Capture"), Some("Захоплення"));
    }

    #[test]
    fn languages_without_wfcd_files() {
        assert_eq!(api_language("ja"), None);
        assert_eq!(api_language("zh-Hant"), None);
        assert_eq!(api_language("en"), None);
        assert_eq!(api_language("zh-Hans"), Some("zh"));
    }
}
