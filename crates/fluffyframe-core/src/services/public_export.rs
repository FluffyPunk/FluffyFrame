//! Live DE public export (original: `services/publicExportSource.ts`).
//!
//! DE serves a tiny LZMA index of hash-suffixed manifest names, then plain-JSON
//! manifests under `/Manifest/`. Manifests are cached under their hashed name, so a
//! new game update invalidates exactly the files that changed.
//!
//! The same export exists in each game language (`index_uk.txt.lzma`, …): the app
//! reads its data from the English one and only item names from the others.

use std::collections::HashMap;

use anyhow::Context;
use serde_json::Value;

use super::{http, json_cache};
use crate::config::constants::{PUBLIC_EXPORT_INDEX_URL, PUBLIC_EXPORT_MANIFEST_BASE};

/// Manifests the app reads, in the order [`load`] hands them over: the order
/// [`ItemDbBuilder`](super::item_database::ItemDbBuilder) needs (textures first, recipes
/// after the items they build). Cosmetics (ExportCustoms/ExportFlavour) are left out.
pub const WANTED: &[&str] = &[
    "ExportManifest",
    "ExportWarframes",
    "ExportWeapons",
    "ExportSentinels",
    "ExportUpgrades",
    "ExportResources",
    "ExportGear",
    "ExportKeys",
    "ExportDrones",
    "ExportFusionBundles",
    "ExportRelicArcane",
    "ExportRecipes",
    "ExportRegions",
];

/// Manifests whose entries carry a name worth translating.
const NAMED: &[&str] = &[
    "ExportWarframes",
    "ExportWeapons",
    "ExportSentinels",
    "ExportUpgrades",
    "ExportResources",
    "ExportRelicArcane",
    "ExportGear",
    "ExportKeys",
    "ExportDrones",
    "ExportFusionBundles",
];

/// The export's language code for an interface language, if DE publishes one.
/// DE's `zh` is Simplified Chinese and `tc` Traditional.
pub fn export_language(code: &str) -> Option<&'static str> {
    Some(match code {
        "de" => "de",
        "es" => "es",
        "fr" => "fr",
        "it" => "it",
        "ja" => "ja",
        "ko" => "ko",
        "pl" => "pl",
        "pt" => "pt",
        "ru" => "ru",
        "tr" => "tr",
        "uk" => "uk",
        "zh-Hans" => "zh",
        "zh-Hant" => "tc",
        _ => return None,
    })
}

/// The array under `key` in a parsed manifest (`ExportRelicArcane` in `ExportRelicArcane`, …).
pub fn array<'a>(manifest: &'a Value, key: &str) -> &'a [Value] {
    manifest.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

/// `ExportWeapons_en.json!00_hash` → (`ExportWeapons`, the full line), for an index in `lang`.
pub fn parse_index(text: &str, lang: &str) -> Vec<(String, String)> {
    let suffix = format!("_{lang}");
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .filter_map(|line| {
            let file = line.split('!').next()?;
            let stem = file.strip_suffix(".json")?;
            let name = stem.strip_suffix(suffix.as_str()).unwrap_or(stem);
            Some((name.to_string(), line.to_string()))
        })
        .collect()
}

fn load_index(lang: &str) -> crate::Result<String> {
    // The English index keeps the cache name it had before other languages were read.
    let cache = if lang == "en" { "export/index.txt".to_string() } else { format!("export/index_{lang}.txt") };
    let url = PUBLIC_EXPORT_INDEX_URL.replace("{lang}", lang);
    match http::get_bytes(&url).and_then(|bytes| {
        let mut out = Vec::new();
        lzma_rs::lzma_decompress(&mut bytes.as_slice(), &mut out)
            .map_err(|e| anyhow::anyhow!("lzma: {e:?}"))?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }) {
        Ok(text) => {
            json_cache::write(&cache, &text);
            Ok(text)
        }
        Err(e) => {
            log::warn!("public export index ({lang}) unavailable ({e}), using cached index");
            json_cache::read(&cache, None).context("no cached public export index")
        }
    }
}

fn cache_name(line: &str) -> String {
    let safe: String = line
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '_' { c } else { '_' })
        .collect();
    format!("export/{safe}")
}

/// Downloads (or reads from cache) every [`WANTED`] English manifest and hands each to
/// `each` in that order. One manifest is parsed at a time: all of them at once
/// peaked at ~75 MB of JSON values.
pub fn load(progress: &dyn Fn(&str), each: impl FnMut(&str, &Value)) -> crate::Result<()> {
    for_each_manifest("en", WANTED, progress, each)
}

/// Item and Warframe ability names in export language `lang` (see [`export_language`]), by uniqueName.
/// A manifest that can't be had is left out, so its items keep their English names.
pub fn load_names(lang: &str) -> HashMap<String, String> {
    let mut names = HashMap::new();
    let _ = for_each_manifest(lang, NAMED, &|_| {}, |_, file| {
        let Some(sections) = file.as_object() else { return };
        for entry in sections.values().filter_map(Value::as_array).flatten() {
            let field = |k: &str| entry.get(k).and_then(Value::as_str);
            if let (Some(unique), Some(name)) = (field("uniqueName"), field("name"))
                && !name.trim().is_empty()
            {
                names.insert(unique.to_string(), name.to_string());
            }
            for ability in entry.get("abilities").and_then(Value::as_array).into_iter().flatten() {
                let field = |k: &str| ability.get(k).and_then(Value::as_str);
                if let (Some(unique), Some(name)) = (field("abilityUniqueName"), field("abilityName")) {
                    names.insert(unique.to_string(), name.to_string());
                }
            }
        }
    });
    names
}

/// Parses the `wanted` manifests in `lang` one by one, in `wanted` order, dropping each
/// after `each` has seen it.
fn for_each_manifest(
    lang: &str,
    wanted: &[&str],
    progress: &dyn Fn(&str),
    mut each: impl FnMut(&str, &Value),
) -> crate::Result<()> {
    let index: HashMap<String, String> = parse_index(&load_index(lang)?, lang).into_iter().collect();
    let mut found = 0;
    for &name in wanted {
        let Some(line) = index.get(name) else { continue };
        progress(name);
        let cache = cache_name(line);
        let text = match json_cache::read(&cache, None) {
            Some(text) => text,
            None if lang != "en" => match http::get_text(&format!("{PUBLIC_EXPORT_MANIFEST_BASE}{line}")) {
                // Names only: a missing translation is no reason to fail the rest.
                Ok(text) => {
                    let text = http::strip_control_chars(&text);
                    json_cache::write(&cache, &text);
                    text
                }
                Err(e) => {
                    log::warn!("{name} ({lang}): {e:#}");
                    continue;
                }
            },
            None => {
                let url = format!("{PUBLIC_EXPORT_MANIFEST_BASE}{line}");
                let text = http::strip_control_chars(&http::get_text(&url)?);
                json_cache::write(&cache, &text);
                text
            }
        };
        let value: Value = serde_json::from_str(&text).with_context(|| format!("parsing {name}"))?;
        drop(text);
        each(name, &value);
        found += 1;
    }
    anyhow::ensure!(found > 0, "public export returned no manifests");
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn index_lines() {
        let parsed = super::parse_index(
            "ExportWeapons_en.json!00_Lp7t\r\nExportManifest.json!00_y10Y\r\n",
            "en",
        );
        assert_eq!(parsed[0].0, "ExportWeapons");
        assert_eq!(parsed[1].0, "ExportManifest");
        assert_eq!(parsed[1].1, "ExportManifest.json!00_y10Y");
        let uk = super::parse_index("ExportWeapons_uk.json!00_N37a\r\n", "uk");
        assert_eq!(uk[0].0, "ExportWeapons");
    }
}
