//! Loadout presets as Underframe (underframe.site) share links.
//!
//! Underframe opens `/share#v1.<base64url JSON>` as a read-only build: its own
//! build object, which names items, mods and arcanes by their English names.
//! A whole loadout is one link: the Warframe's build, with the weapons and the
//! companion as its partner builds, each carried as a share link of its own.
//!
//! Two things the inventory lacks come from Underframe's site data: slot
//! polarities the item comes with (DE only records forma'd slots) and its names,
//! to report what Underframe will not recognize.

use std::collections::{HashMap, HashSet};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};

use super::inventory::{ARCHON_SHARD_SLOTS, ArchonShard};
use super::item_database::ItemDb;
use super::loadouts::{LoadoutItem, LoadoutPreset, LoadoutSlot, SlottedMod};
use super::rivens::{self, OwnedRiven};
use super::{http, json_cache};
use crate::config::constants::{UNDERFRAME_DATA_TTL, UNDERFRAME_SITE};

/// Polarity of a slot with none.
const NO_POLARITY: &str = "AP_UNIVERSAL";

/// Underframe's catalogue, trimmed to what an export needs.
#[derive(Debug, Default)]
pub struct UnderframeData {
    mods: HashSet<String>,
    arcanes: HashSet<String>,
    /// Warframes, weapons and companions.
    items: HashSet<String>,
    /// Weapon name → its build type ("Primary", "Melee"…).
    weapon_types: HashMap<String, String>,
    /// Companion name → Underframe build type ("Beast" or "Sentinel").
    companion_types: HashMap<String, &'static str>,
    /// Item name → innate polarity per slot, in DE's slot order.
    polarities: HashMap<String, Vec<String>>,
    /// Lowercase hue ("crimson") → (base effects, tauforged effects).
    shard_effects: HashMap<String, (Vec<String>, Vec<String>)>,
}

impl UnderframeData {
    /// Underframe's site data (~5 MB), cached for a day.
    pub fn load() -> crate::Result<Self> {
        let url = format!("{UNDERFRAME_SITE}/api/data");
        let text = json_cache::fetch_cached("underframe-data.json", UNDERFRAME_DATA_TTL, || http::get_text(&url))?;
        Ok(Self::parse(&serde_json::from_str(&text)?))
    }

    pub fn parse(root: &Value) -> Self {
        let list = |key: &str| root.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
        let names = |key: &str, field: &str| -> HashSet<String> {
            list(key).iter().filter_map(|v| v.get(field).and_then(Value::as_str)).map(str::to_string).collect()
        };
        let strings = |v: Option<&Value>| -> Vec<String> {
            v.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
        };
        let mut items = names("warframes", "name");
        items.extend(names("weapons", "name"));
        items.extend(names("companions", "name"));
        let companion_types = list("companions")
            .iter()
            .filter_map(|c| {
                let name = c.get("name")?.as_str()?.to_string();
                let beast = c.get("Mod_Type").and_then(Value::as_str) == Some("Beast");
                Some((name, if beast { "Beast" } else { "Sentinel" }))
            })
            .collect();
        let weapon_types = list("weapons")
            .iter()
            .filter_map(|w| Some((w.get("name")?.as_str()?.to_string(), w.get("type")?.as_str()?.to_string())))
            .collect();
        let polarities = list("polarities")
            .iter()
            .filter_map(|p| Some((p.get("name")?.as_str()?.to_string(), strings(p.get("polarities")))))
            .collect();
        let shards = root.get("archon_shards").and_then(|s| s.get("Archon Shards"));
        let shard_effects = shards
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|s| {
                let hue = s.get("Shard Type")?.as_str()?.split_whitespace().next()?.to_lowercase();
                Some((hue, (strings(s.get("Base Effects")), strings(s.get("Taufurged Effects")))))
            })
            .collect();
        Self {
            mods: names("mods", "Local Name"),
            arcanes: names("arcanes", "arcane_name"),
            items,
            weapon_types,
            companion_types,
            polarities,
            shard_effects,
        }
    }

    /// The effect text Underframe lists for a shard. Known stats pick their
    /// entry by position (Underframe lists each hue's effects in the game's
    /// order); any other falls back to the entry sharing the most words with it.
    fn shard_effect(&self, shard: &ArchonShard) -> Option<String> {
        let (base, tau) = self.shard_effects.get(&shard.color?.label().to_lowercase())?;
        let effects = if shard.tauforged { tau } else { base };
        let stat = shard.stat_label();
        if let Some((_, i)) = SHARD_EFFECT_ORDER.iter().find(|(label, _)| label.eq_ignore_ascii_case(&stat)) {
            return effects.get(*i).cloned();
        }
        // Words cut to a 5-letter stem, so "Corrosive Stack" meets "stacks of Corrosion".
        let words = |text: &str| -> HashSet<String> {
            text.split(|c: char| !c.is_ascii_alphabetic())
                .filter(|w| w.len() > 2)
                .map(|w| {
                    let w = w.to_lowercase();
                    let w = if w == "crit" { "critical".to_string() } else { w };
                    w.chars().take(5).collect()
                })
                .collect()
        };
        let stat = words(&stat);
        effects
            .iter()
            .map(|e| (words(e).intersection(&stat).count(), e))
            .filter(|(n, _)| *n > 0)
            .max_by_key(|(n, _)| *n)
            .map(|(_, e)| e.clone())
    }
}

/// Shard stat (from DE's upgrade path, see [`ArchonShard::stat_label`]) → its
/// place in Underframe's effect list for the hue. Word matching alone mixes up
/// the look-alikes ("Starting Energy" vs "Energy Orbs", the "Ability Damage on
/// enemies affected by …" family that DE calls "… Damage Boost").
const SHARD_EFFECT_ORDER: &[(&str, usize)] = &[
    // Crimson
    ("Melee Crit Damage", 0),
    ("Primary Status Chance", 1),
    ("Secondary Crit Chance", 2),
    ("Ability Strength", 3),
    ("Ability Duration", 4),
    // Amber
    ("Starting Energy", 0),
    ("Health Orb Effectiveness", 1),
    ("Energy Orb Effectiveness", 2),
    ("Casting Speed", 3),
    ("Parkour Velocity", 4),
    // Azure
    ("Health Max", 0),
    ("Shield Max", 1),
    ("Energy Max", 2),
    ("Armour Max", 3),
    ("Health Regen", 4),
    // Topaz
    ("Weapon Crit Boost From Heat", 2),
    ("Radiation Damage Boost", 3),
    // Emerald
    ("Toxin Damage", 0),
    ("Toxin Heal", 1),
    ("Corrosive Damage Boost", 2),
    ("Corrosive Stack", 3),
    // Violet
    ("Electric Damage Boost", 0),
    ("Electric Damage", 1),
    ("Crit Damage Boost", 2),
];

/// A preset's share link, and the names Underframe won't know (left out or empty there).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareLink {
    pub url: String,
    pub unmatched: Vec<String>,
}

/// Mod slots of an Underframe build, each as the DE upgrade index it holds
/// (`None`: a slot Underframe has and the item lacks), and the DE indices of
/// its arcanes. `kind` is the Underframe build type.
///
/// Underframe puts aura/stance and exilus first, and its normal slots run the
/// other way round from DE's (it reads innate polarities as `[7 - slot]`).
fn layout(slot: LoadoutSlot, kind: &str) -> (Vec<Option<usize>>, Vec<usize>) {
    let reversed = || (0..8).rev().map(Some);
    let first = |special: [Option<usize>; 2]| special.into_iter().chain(reversed()).collect();
    match (slot, kind) {
        (LoadoutSlot::Warframe, _) => (first([Some(8), Some(9)]), vec![10, 11]),
        (LoadoutSlot::Melee | LoadoutSlot::ExaltedMelee, _) => (first([Some(8), Some(9)]), vec![10]),
        // A stance-less exalted melee: Underframe keeps a stance slot, left empty.
        (LoadoutSlot::Exalted, "Melee") => (first([None, Some(8)]), vec![9]),
        (LoadoutSlot::Primary | LoadoutSlot::Secondary | LoadoutSlot::Exalted | LoadoutSlot::RoboticWeapon, _) => (reversed().chain([Some(8)]).collect(), vec![9]),
        (LoadoutSlot::Archgun, _) => (reversed().collect(), vec![8, 9]),
        (LoadoutSlot::Companion, _) => ((0..10).rev().map(Some).collect(), vec![]),
        // Claws: the posture (DE 8) goes in a field of its own.
        (LoadoutSlot::CompanionWeapon, _) => (reversed().collect(), vec![]),
    }
}

/// Innate claw polarities in DE order: Underframe gives every beast's claws a
/// Madurai slot (and a Penjaga posture).
const CLAW_POLARITIES: [&str; 8] = ["", "", "", "", "", "", "", "AP_ATTACK"];

fn token(build: &Value) -> String {
    let payload = json!({ "version": 1, "build": build });
    format!("v1.{}", URL_SAFE_NO_PAD.encode(payload.to_string()))
}

/// Records `name` as unknown to Underframe unless `known` has it.
fn check(unmatched: &mut Vec<String>, name: String, known: Option<&HashSet<String>>) -> String {
    if !known.is_some_and(|k| k.contains(&name)) && !unmatched.contains(&name) {
        unmatched.push(name.clone());
    }
    name
}

/// A slot's mod as Underframe stores it (rivens with their rolls).
fn mod_value(m: Option<&SlottedMod>, db: &ItemDb, data: &UnderframeData, unmatched: &mut Vec<String>) -> Value {
    let Some(m) = m else { return Value::Null };
    if !rivens::is_riven_type(&m.unique_name) {
        return json!({ "name": check(unmatched, db.name(&m.unique_name), Some(&data.mods)), "rank": m.rank });
    }
    let riven = m.riven.as_ref().and_then(|r| riven_mod(r, db, &mut |stat| {
        check(unmatched, stat, None);
    }));
    riven.unwrap_or_else(|| {
        check(unmatched, "Veiled riven".to_string(), None);
        Value::Null
    })
}

/// Mods and polarities of an item's slots: forma'd polarity, else the slot's
/// innate one (DE order), else none.
fn slots_value(
    item: &LoadoutItem,
    slots: &[Option<usize>],
    innate: &[&str],
    db: &ItemDb,
    data: &UnderframeData,
    unmatched: &mut Vec<String>,
) -> (Vec<Value>, Vec<String>) {
    let upgrade = |i: Option<usize>| i.and_then(|i| item.upgrades.get(i)).and_then(Option::as_ref);
    let mods = slots.iter().map(|&i| mod_value(upgrade(i), db, data, unmatched)).collect();
    let polarities = slots
        .iter()
        .map(|&i| {
            let Some(i) = i else { return NO_POLARITY.to_string() };
            let forma = item.polarities.iter().find(|(slot, _)| *slot == i).map(|(_, p)| p.as_str());
            forma.or_else(|| innate.get(i).copied()).filter(|p| !p.is_empty()).unwrap_or(NO_POLARITY).to_string()
        })
        .collect();
    (mods, polarities)
}

/// Underframe's name for an item. Exalted weapons drop "Prime" (Underframe
/// lists "Iron Staff", not "Iron Staff Prime").
fn item_name(item: &LoadoutItem, db: &ItemDb, data: &UnderframeData) -> String {
    let name = item.name(db);
    match item.slot {
        // A kitgun is its chamber per slot ("Gaze (Primary)"); a zaw its strike.
        LoadoutSlot::Primary | LoadoutSlot::Secondary if !item.modular_parts.is_empty() => {
            format!("{name} ({})", item.slot.label())
        }
        LoadoutSlot::Exalted | LoadoutSlot::ExaltedMelee if !data.items.contains(&name) => name
            .strip_suffix(" Prime")
            .filter(|base| data.items.contains(*base))
            .map_or(name.clone(), str::to_string),
        _ => name,
    }
}

/// One item's Underframe build (a beast's with its `claws`), noting names
/// Underframe doesn't have.
fn build(
    name: &str,
    item: &LoadoutItem,
    claws: Option<&LoadoutItem>,
    db: &ItemDb,
    data: &UnderframeData,
    unmatched: &mut Vec<String>,
) -> Value {
    let item_name = check(unmatched, item_name(item, db, data), Some(&data.items));
    // Khora's Venari rides in the exalted slot but is modded as a companion.
    let slot = match item.slot {
        LoadoutSlot::Exalted | LoadoutSlot::ExaltedMelee if data.companion_types.contains_key(&item_name) => LoadoutSlot::Companion,
        slot => slot,
    };
    let kind = match slot {
        LoadoutSlot::Companion => data.companion_types.get(&item_name).copied().unwrap_or(match item.collection.as_str() {
            "KubrowPets" => "Beast",
            _ => "Sentinel",
        }),
        LoadoutSlot::Exalted | LoadoutSlot::ExaltedMelee => data.weapon_types.get(&item_name).map_or("Melee", String::as_str),
        // Underframe files robotic weapons as primaries or secondaries.
        LoadoutSlot::RoboticWeapon => data.weapon_types.get(&item_name).map_or("Primary", String::as_str),
        slot => slot.label(),
    };

    let (slots, arcane_slots) = layout(slot, kind);
    let innate: Vec<&str> = data.polarities.get(&item_name).map(|p| p.iter().map(String::as_str).collect()).unwrap_or_default();
    let (mods, polarities) = slots_value(item, &slots, &innate, db, data, unmatched);
    let arcanes: Vec<Value> = arcane_slots
        .iter()
        .map(|&i| match item.upgrades.get(i).and_then(Option::as_ref) {
            Some(a) => Value::String(check(unmatched, db.name(&a.unique_name), Some(&data.arcanes))),
            None => Value::Null,
        })
        .collect();

    // Underframe empties the sockets unless all five are there.
    let mut shards: Vec<Value> = item
        .shards
        .iter()
        .filter_map(|s| match (s.color, data.shard_effect(s)) {
            (Some(color), Some(effect)) => Some(json!({
                "type": color.label().to_lowercase(),
                "effect": effect,
                "isTaufurged": s.tauforged,
            })),
            _ => {
                check(unmatched, format!("{} archon shard", s.stat_label()), None);
                None
            }
        })
        .collect();
    if item.slot == LoadoutSlot::Warframe {
        shards.resize(ARCHON_SHARD_SLOTS, Value::Null);
    }

    let mut b = json!({
        "name": name,
        "type": kind,
        "itemName": item_name,
        "mods": mods,
        "arcanes": arcanes,
        "arcaneEnabled": !arcane_slots.is_empty(),
        "archon_shards": shards,
        "customPolarities": polarities,
        "potatoEnabled": item.potato,
        "partnerBuilds": [],
        "description": "",
        "tags": {},
        "helminth": null,
        "progenitor": null,
        "activeConditionals": {},
        "companionWeaponMods": [],
        "customFireModes": [],
        "externalStatuses": [],
        "externalBuffs": [],
        "externalWeaponBuffs": [],
    });
    if let Some(claws) = claws.filter(|_| kind == "Beast") {
        let (slots, _) = layout(LoadoutSlot::CompanionWeapon, kind);
        let (mods, polarities) = slots_value(claws, &slots, &CLAW_POLARITIES, db, data, unmatched);
        b["companionWeaponMods"] = json!(mods);
        b["companionWeaponPolarities"] = json!(polarities);
        b["companionPosture"] = mod_value(claws.upgrades.get(8).and_then(Option::as_ref), db, data, unmatched);
    }
    if !item.incarnon.is_empty() {
        // Underframe numbers perks from 1; evolution I has no choice, only the form.
        let perk = |evolution: usize| item.incarnon.get(evolution - 1).map(|p| p + 1);
        b["incarnon"] = json!({
            "evolution_1_active": true,
            "evolution_2_perk": perk(2),
            "evolution_3_perk": perk(3),
            "evolution_4_perk": perk(4),
            "evolution_5_perk": perk(5),
        });
    }
    // Modular weapons carry their other parts by name.
    let part = |key: &str| {
        item.modular_parts.iter().find(|p| p.rsplit('/').next().is_some_and(|leaf| leaf.contains(key))).map(|p| db.name(p))
    };
    match item.slot {
        LoadoutSlot::Primary | LoadoutSlot::Secondary if !item.modular_parts.is_empty() => {
            b["kitgunGrip"] = json!(part("Handle"));
            b["kitgunLoader"] = json!(part("Clip"));
        }
        LoadoutSlot::Melee if !item.modular_parts.is_empty() => {
            b["zawGrip"] = json!(part("Handle"));
            b["zawLink"] = json!(part("Balance"));
        }
        _ => {}
    }
    b
}

/// Underframe's name for a riven stat tag (its `riven_stats` keys); `None` for
/// the few it models differently.
fn riven_stat(tag: &str) -> Option<String> {
    let name = match tag {
        "WeaponCritChanceMod" => "Critical Chance",
        "WeaponCritDamageMod" => "Critical Damage",
        "WeaponFireIterationsMod" => "Multishot",
        "WeaponFireRateMod" => "Fire Rate/Attack Speed",
        "WeaponDamageAmountMod" => "BaseDamage",
        "WeaponMeleeDamageMod" => "Melee Damage",
        "WeaponReloadSpeedMod" => "Reload Speed",
        "WeaponStunChanceMod" => "Status Chance",
        "WeaponProcTimeMod" => "Status Duration",
        "WeaponPunctureDepthMod" => "Punch Through",
        "WeaponClipMaxMod" => "Magazine Capacity",
        "WeaponAmmoMaxMod" => "Ammo Maximum",
        "WeaponRecoilReductionMod" => "Recoil",
        "WeaponZoomFovMod" => "Zoom",
        "WeaponProjectileSpeedMod" => "Projectile Speed",
        "WeaponImpactDamageMod" => "ImpactDamage",
        "WeaponArmorPiercingDamageMod" => "PunctureDamage",
        "WeaponSlashDamageMod" => "SlashDamage",
        "WeaponFreezeDamageMod" => "ColdDamage",
        "WeaponFireDamageMod" => "HeatDamage",
        "WeaponElectricityDamageMod" => "ElectricityDamage",
        "WeaponToxinDamageMod" => "ToxinDamage",
        "WeaponBlastDamageMod" => "BlastDamage",
        "WeaponCorrosiveDamageMod" => "CorrosiveDamage",
        "WeaponGasDamageMod" => "GasDamage",
        "WeaponMagneticDamageMod" => "MagneticDamage",
        "WeaponRadiationDamageMod" => "RadiationDamage",
        "WeaponViralDamageMod" => "ViralDamage",
        "WeaponMeleeRangeIncMod" => "Range",
        "ComboDurationMod" => "Combo Duration",
        "SlideAttackCritChanceMod" => "Critical ChanceonSlide Attack",
        "WeaponMeleeFinisherDamageMod" => "FinisherDamage",
        "WeaponMeleeComboEfficiencyMod" => "Heavy Attack Efficiency",
        "WeaponMeleeComboBonusOnHitMod" => "AdditionalCombo CountChance",
        "WeaponAmmoEfficiency" => "Ammo Efficiency",
        "WeaponStatusDamage" => "Status Damage",
        "WeaponWeakpointDamage" => "Weak Point Damage",
        "WeaponWeakpointCriticalChance" => "Weak Point Critical Chance",
        "WeaponMagazineReloadHolstered" => "Magazine Reload While Holstered",
        "WeaponMeleeHeavyAttackChargeMod" => "Heavy Attack Windup Speed",
        "WeaponMeleeHeavyAttackDamageMod" => "Heavy Attack Damage",
        "WeaponMeleeSlamDamageMod" => "Slam Damage",
        "WeaponMeleeParryAngleMod" => "Parry Angle",
        _ => {
            let faction = tag.strip_prefix("WeaponFactionDamage").or_else(|| tag.strip_prefix("WeaponMeleeFactionDamage"))?;
            return Some(format!("Damage vs.{faction}"));
        }
    };
    Some(name.to_string())
}

/// The riven family Underframe files a weapon's rivens under (its
/// `getRivenFamilyName`): variants share their base weapon's riven.
fn riven_family(weapon: &str) -> String {
    match weapon {
        "Dex Furis" => return "Afuris".into(),
        "Pangolin Prime" | "Pangolin" => return "Pangolin Sword".into(),
        _ => {}
    }
    const PREFIXES: &[&str] = &[
        "Kuva", "Tenet", "Coda", "Dex", "Prisma", "Carmine", "Mara", "Ceti", "Synoid", "Secura", "Rakta", "Sancti", "Telos", "Vaykor",
    ];
    const SUFFIXES: &[&str] = &["Prime", "Vandal", "Wraith", "Dex", "Umbra", "Prisma", "Carmine"];
    let name = weapon.trim().strip_prefix("MK1-").unwrap_or(weapon.trim());
    let name = PREFIXES.iter().find_map(|p| name.strip_prefix(p)?.strip_prefix(' ')).unwrap_or(name);
    let name = SUFFIXES.iter().find_map(|s| name.strip_suffix(s)?.strip_suffix(' ')).unwrap_or(name);
    name.trim().to_string()
}

/// An unveiled riven as Underframe stores one. It scales each stored value by
/// disposition × (rank + 1) / 9 and shows `%` stats ×100, so the card values are
/// divided back; stats it lacks are reported through `missing`.
fn riven_mod(riven: &OwnedRiven, db: &ItemDb, missing: &mut dyn FnMut(String)) -> Option<Value> {
    let decoded = rivens::decode(riven, &db.rivens, None)?;
    let scale = decoded.disposition * (riven.rank + 1) as f64 / (rivens::MAX_RANK + 1) as f64;
    let stats: Vec<Value> = decoded
        .stats
        .iter()
        .filter_map(|s| {
            let Some(name) = riven_stat(&s.tag) else {
                missing(format!("{} (riven stat)", s.name));
                return None;
            };
            let unit = match name.as_str() {
                "Punch Through" | "Range" => "m",
                "Combo Duration" => "s",
                _ => "%",
            };
            // Multipliers ("x1.08 Damage vs. Grineer") are stored as the bonus over 1.
            let shown = if s.multiplier { s.value - 1.0 } else if unit == "%" { s.value / 100.0 } else { s.value };
            // Underframe shows recoil negated (a buff reduces it).
            let shown = if name == "Recoil" { -shown } else { shown };
            Some(json!({ "name": name, "value": shown / scale, "unit": unit }))
        })
        .collect();
    let family = riven_family(&decoded.weapon_name);
    Some(json!({
        "isRiven": true,
        "id": riven.item_id.clone().unwrap_or_else(|| "riven".into()),
        "name": format!("{family} Riven Mod"),
        "family": family,
        "disposition": decoded.disposition,
        "rank": riven.rank,
        "stats": stats,
    }))
}

/// The preset as one link: its Warframe (else its first item) with the rest
/// linked as partner builds. `None` for a preset with no gear.
pub fn share_link(preset: &LoadoutPreset, db: &ItemDb, data: &UnderframeData) -> Option<ShareLink> {
    let lead = preset.items.iter().position(|i| i.slot == LoadoutSlot::Warframe).unwrap_or(0);
    let main = preset.items.get(lead)?;
    let mut unmatched = Vec::new();

    let mut partner_names: Vec<String> = Vec::new();
    let mut partner_links = serde_json::Map::new();
    // Claws are modded on the beast's build, not built on their own.
    let claws = preset.items.iter().find(|i| i.slot == LoadoutSlot::CompanionWeapon);
    let partners = preset.items.iter().enumerate().filter(|(i, item)| *i != lead && item.slot != LoadoutSlot::CompanionWeapon);
    for (_, item) in partners {
        // Partner builds are found by name, so two items with one name need telling apart.
        let mut name = item.name(db);
        if partner_names.contains(&name) {
            name = format!("{name} ({})", item.slot.label());
        }
        let b = build(&name, item, claws, db, data, &mut unmatched);
        partner_links.insert(name.clone(), Value::String(format!("/share#{}", token(&b))));
        partner_names.push(name);
    }

    let name = preset.name.clone().unwrap_or_else(|| main.name(db));
    let mut b = build(&name, main, claws, db, data, &mut unmatched);
    b["partnerBuilds"] = json!(partner_names);
    b["partnerBuildLinks"] = Value::Object(partner_links);
    Some(ShareLink { url: format!("{UNDERFRAME_SITE}/share#{}", token(&b)), unmatched })
}

/// One item of a preset as a build of its own, with no partners. Claws share
/// their beast's build, where Underframe keeps them.
pub fn item_link(preset: &LoadoutPreset, index: usize, db: &ItemDb, data: &UnderframeData) -> Option<ShareLink> {
    let claws = preset.items.iter().find(|i| i.slot == LoadoutSlot::CompanionWeapon);
    let item = match preset.items.get(index)? {
        i if i.slot == LoadoutSlot::CompanionWeapon => preset.items.iter().find(|i| i.slot == LoadoutSlot::Companion)?,
        i => i,
    };
    let mut unmatched = Vec::new();
    let b = build(&item.name(db), item, claws, db, data, &mut unmatched);
    Some(ShareLink { url: format!("{UNDERFRAME_SITE}/share#{}", token(&b)), unmatched })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::inventory::ShardColor;
    use crate::services::item_database::{ItemInfo, ItemKind};
    use crate::services::loadouts::SlottedMod;

    fn data() -> UnderframeData {
        UnderframeData::parse(&json!({
            "mods": [{"Local Name": "Energy Siphon"}, {"Local Name": "Vitality"}],
            "arcanes": [{"arcane_name": "Arcane Energize"}],
            "warframes": [{"name": "Xaku Prime"}],
            "weapons": [{"name": "Rubico Prime", "type": "Primary"}, {"name": "Whipclaw", "type": "Melee"}],
            "companions": [{"name": "Smeeta Kavat", "Mod_Type": "Beast"}],
            "polarities": [{"name": "Xaku Prime", "polarities": ["AP_UNIVERSAL", "", "", "AP_DEFENSE", "", "", "AP_ATTACK", "AP_DEFENSE", "AP_TACTIC", ""]}],
            "archon_shards": {"Archon Shards": [{"Shard Type": "Crimson Archon Shard",
                "Base Effects": ["+25% Melee Critical Damage", "+25% Primary Status Chance", "+25% Secondary Critical Chance", "+10% Ability Strength", "+10% Ability Duration"],
                "Taufurged Effects": ["+37.5% Melee Critical Damage", "+37.5% Primary Status Chance", "+37.5% Secondary Critical Chance", "+15% Ability Strength", "+15% Ability Duration"]}]}
        }))
    }

    fn item(slot: LoadoutSlot, unique: &str, upgrades: Vec<Option<SlottedMod>>) -> LoadoutItem {
        LoadoutItem {
            slot,
            unique_name: unique.into(),
            collection: String::new(),
            config: 0,
            config_name: None,
            upgrades,
            polarities: Vec::new(),
            forma: 0,
            shards: Vec::new(),
            potato: true,
            modular_parts: Vec::new(),
            incarnon: Vec::new(),
            subsume: None,
        }
    }

    fn info(unique: &str, name: &str) -> ItemInfo {
        ItemInfo {
            unique_name: unique.into(),
            name: name.into(),
            description: String::new(),
            kind: ItemKind::Mod,
            product_category: None,
            mastery_req: 0,
            ducats: None,
            texture: None,
            max_rank: None,
            rarity: None,
            polarity: None,
            base_drain: None,
            mod_type: None,
            compat_name: None,
            masterable: false,
            max_level: 30,
            vaulted: false,
        }
    }

    fn decode(link: &str) -> Value {
        let token = link.split_once("#v1.").unwrap().1;
        let payload: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(token).unwrap()).unwrap();
        assert_eq!(payload["version"], 1);
        payload["build"].clone()
    }

    #[test]
    fn layouts_cover_every_upgrade_slot_once() {
        use LoadoutSlot::*;
        let cases = [
            (Warframe, "Warframe", 12),
            (Melee, "Melee", 11),
            (ExaltedMelee, "Melee", 11),
            (Exalted, "Melee", 10),
            (Exalted, "Secondary", 10),
            (Primary, "Primary", 10),
            (Archgun, "Archgun", 10),
            (Companion, "Beast", 10),
            (CompanionWeapon, "Beast", 8),
            (RoboticWeapon, "Primary", 10),
        ];
        for (slot, kind, n) in cases {
            let (mods, arcanes) = layout(slot, kind);
            let mut all: Vec<usize> = mods.iter().flatten().chain(&arcanes).copied().collect();
            all.sort();
            assert_eq!(all, (0..n).collect::<Vec<_>>(), "{slot:?} as {kind}");
        }
    }

    #[test]
    fn links_a_whole_loadout() {
        let db = ItemDb::default();
        let up = |u: &str, rank| Some(SlottedMod { unique_name: u.into(), rank, riven: None });
        let mut frame_upgrades = vec![None; 12];
        frame_upgrades[7] = up("/Mods/Vitality", 10);
        frame_upgrades[8] = up("/Mods/EnergySiphon", 5);
        frame_upgrades[10] = up("/Arcanes/Energize", 5);
        frame_upgrades[0] = up("/Lotus/Upgrades/Mods/Randomized/LotusRifleRandomModRare", 8);
        let mut frame = item(LoadoutSlot::Warframe, "/Frames/XakuPrime", frame_upgrades);
        frame.polarities = vec![(3, "AP_ATTACK".into()), (9, "AP_ANY".into())];
        frame.shards = vec![ArchonShard {
            color: Some(ShardColor::Crimson),
            tauforged: true,
            upgrade: "/Lotus/Upgrades/Invigorations/ArchonCrystalUpgrades/ArchonCrystalUpgradeWarframeAbilityStrengthMythic".into(),
        }];
        let preset = LoadoutPreset {
            index: 0,
            name: Some("Main".into()),
            favorite: false,
            focus: None,
            items: vec![item(LoadoutSlot::Primary, "/Weapons/RubicoPrime", vec![]), frame],
        };
        let mut db = db;
        for (u, n) in [
            ("/Frames/XakuPrime", "Xaku Prime"),
            ("/Weapons/RubicoPrime", "Rubico Prime"),
            ("/Mods/Vitality", "Vitality"),
            ("/Mods/EnergySiphon", "Energy Siphon"),
            ("/Arcanes/Energize", "Arcane Energize"),
        ] {
            db.items.insert(u.into(), info(u, n));
        }

        let link = share_link(&preset, &db, &data()).unwrap();
        assert!(link.url.starts_with("https://www.underframe.site/share#v1."));
        assert_eq!(link.unmatched, ["Veiled riven"], "a riven without rolls is left out");

        let b = decode(&link.url);
        assert_eq!((b["name"].as_str(), b["type"].as_str(), b["itemName"].as_str()), (Some("Main"), Some("Warframe"), Some("Xaku Prime")));
        // Aura first, exilus next, then DE slot 7 down to 0.
        assert_eq!(b["mods"][0], json!({"name": "Energy Siphon", "rank": 5}));
        assert_eq!(b["mods"][2], json!({"name": "Vitality", "rank": 10}));
        assert_eq!(b["mods"][9], Value::Null, "a riven is left out");
        assert_eq!(b["arcanes"], json!(["Arcane Energize", null]));
        // Forma'd slots win over innate ones; slots with neither have no polarity.
        assert_eq!(
            b["customPolarities"],
            json!(["AP_TACTIC", "AP_ANY", "AP_DEFENSE", "AP_ATTACK", "AP_UNIVERSAL", "AP_UNIVERSAL", "AP_ATTACK", "AP_UNIVERSAL", "AP_UNIVERSAL", "AP_UNIVERSAL"])
        );
        assert_eq!(
            b["archon_shards"],
            json!([{"type": "crimson", "effect": "+15% Ability Strength", "isTaufurged": true}, null, null, null, null]),
            "Underframe drops the shards unless all five sockets are sent"
        );

        assert_eq!(b["partnerBuilds"], json!(["Rubico Prime"]));
        let partner = b["partnerBuildLinks"]["Rubico Prime"].as_str().unwrap();
        assert!(partner.starts_with("/share#v1."));
        let p = decode(partner);
        assert_eq!((p["type"].as_str(), p["itemName"].as_str()), (Some("Primary"), Some("Rubico Prime")));
        assert_eq!(p["mods"].as_array().unwrap().len(), 9);
    }

    #[test]
    fn riven_families_drop_variant_words() {
        assert_eq!(riven_family("Kuva Nukor"), "Nukor");
        assert_eq!(riven_family("Rubico Prime"), "Rubico");
        assert_eq!(riven_family("MK1-Braton"), "Braton");
        assert_eq!(riven_family("Dex Furis"), "Afuris");
        assert_eq!(riven_stat("WeaponMeleeFactionDamageGrineer").as_deref(), Some("Damage vs.Grineer"));
        assert_eq!(riven_stat("WeaponMeleeComboInitialBonusMod"), None);
    }

    #[test]
    fn modular_and_incarnon_weapons() {
        let mut db = ItemDb::default();
        let parts = ["/K/SUModularSecondaryBarrelDPart", "/K/SUModularPrimaryHandleCPart", "/K/SUModularCritICapIClipPart"];
        for (u, n) in parts.iter().zip(["Gaze", "Steadyslam", "Bashrack"]) {
            db.items.insert(u.to_string(), info(u, n));
        }
        let mut kitgun = item(LoadoutSlot::Primary, "/Lotus/Weapons/LotusModularPrimaryBeam", vec![]);
        kitgun.modular_parts = parts.iter().map(|p| p.to_string()).collect();
        kitgun.incarnon = vec![0, 1, 2];
        let mut unmatched = Vec::new();
        let b = build("Kitgun", &kitgun, None, &db, &data(), &mut unmatched);
        assert_eq!(b["itemName"], "Gaze (Primary)");
        assert_eq!((b["kitgunGrip"].as_str(), b["kitgunLoader"].as_str()), (Some("Steadyslam"), Some("Bashrack")));
        assert_eq!(
            b["incarnon"],
            json!({"evolution_1_active": true, "evolution_2_perk": 2, "evolution_3_perk": 3, "evolution_4_perk": null, "evolution_5_perk": null})
        );
    }

    #[test]
    fn exalted_weapons_and_beast_claws() {
        let mut db = ItemDb::default();
        for (u, n) in [
            ("/Khora/KhoraWhipclawWeaponPrime", "Whipclaw Prime"),
            ("/Pets/SmeetaKavat", "Smeeta Kavat"),
            ("/Mods/Claw", "Bite"),
            ("/Stances/BeastVIPStance", "Assassin Posture"),
            ("/Mods/Melee", "Pressure Point"),
            ("/Arcanes/Duplicate", "Melee Duplicate"),
        ] {
            db.items.insert(u.into(), info(u, n));
        }
        let up = |u: &str| Some(SlottedMod { unique_name: u.into(), rank: 3, riven: None });
        // No stance: mods, exilus at 8, arcane at 9.
        let mut upgrades = vec![None; 10];
        upgrades[0] = up("/Mods/Melee");
        upgrades[9] = up("/Arcanes/Duplicate");
        let whip = item(LoadoutSlot::Exalted, "/Khora/KhoraWhipclawWeaponPrime", upgrades);
        let mut unmatched = Vec::new();
        let b = build("Whip", &whip, None, &db, &data(), &mut unmatched);
        assert_eq!((b["type"].as_str(), b["itemName"].as_str()), (Some("Melee"), Some("Whipclaw")), "exalted names drop Prime");
        assert_eq!(b["mods"][0], Value::Null, "Underframe's stance slot stays empty");
        assert_eq!(b["mods"][9]["name"], "Pressure Point", "DE slot 0 is Underframe's last");
        assert_eq!(b["arcanes"], json!(["Melee Duplicate"]));

        let mut claw_upgrades = vec![None; 9];
        claw_upgrades[7] = up("/Mods/Claw");
        claw_upgrades[8] = up("/Stances/BeastVIPStance");
        let mut claws = item(LoadoutSlot::CompanionWeapon, "/Pets/SmeetaClaws", claw_upgrades);
        claws.polarities = vec![(0, "AP_TACTIC".into())];
        let pet = item(LoadoutSlot::Companion, "/Pets/SmeetaKavat", vec![]);
        let b = build("Pet", &pet, Some(&claws), &db, &data(), &mut unmatched);
        assert_eq!(b["type"], "Beast");
        assert_eq!(b["companionPosture"], json!({"name": "Assassin Posture", "rank": 3}));
        assert_eq!(b["companionWeaponMods"].as_array().unwrap().len(), 8);
        assert_eq!(b["companionWeaponMods"][0], json!({"name": "Bite", "rank": 3}));
        assert_eq!(b["companionWeaponPolarities"][0], "AP_ATTACK", "the innate claw Madurai");
        assert_eq!(b["companionWeaponPolarities"][7], "AP_TACTIC", "forma on DE slot 0");
        assert_eq!(b["archon_shards"], json!([]), "only Warframes have sockets");
    }

    #[test]
    fn shares_one_item_without_partners() {
        let mut db = ItemDb::default();
        db.items.insert("/Pets/SmeetaKavat".into(), info("/Pets/SmeetaKavat", "Smeeta Kavat"));
        let preset = LoadoutPreset {
            index: 0,
            name: Some("Main".into()),
            favorite: false,
            focus: None,
            items: vec![
                item(LoadoutSlot::Companion, "/Pets/SmeetaKavat", vec![]),
                item(LoadoutSlot::CompanionWeapon, "/Pets/SmeetaClaws", vec![None; 9]),
            ],
        };
        let companion = decode(&item_link(&preset, 0, &db, &data()).unwrap().url);
        assert_eq!((companion["name"].as_str(), companion["type"].as_str()), (Some("Smeeta Kavat"), Some("Beast")));
        assert_eq!(companion["partnerBuilds"], json!([]));
        assert_eq!(companion["companionWeaponMods"].as_array().unwrap().len(), 8, "claws ride on the beast");
        let claws = item_link(&preset, 1, &db, &data()).unwrap();
        assert_eq!(decode(&claws.url), companion, "the claws card shares the beast's build");
        assert!(item_link(&preset, 2, &db, &data()).is_none());
    }
}
