//! Item database built from DE's public export (original: `services/itemDatabase.ts`,
//! `services/regionNames.ts`, `config/shared/displayName.ts`).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::public_export::array;
use crate::config::constants::PUBLIC_EXPORT_IMAGE_BASE;
use crate::config::game_tables::{self, split_camel};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ItemKind {
    Warframe,
    Archwing,
    Necramech,
    Primary,
    Secondary,
    Melee,
    ArchGun,
    ArchMelee,
    Amp,
    Companion,
    CompanionWeapon,
    KDrive,
    Mod,
    Arcane,
    Relic,
    Resource,
    Component,
    Blueprint,
    Gear,
    Key,
    Drone,
    Endo,
    Other,
}

impl ItemKind {
    pub fn label(self) -> &'static str {
        match self {
            ItemKind::Warframe => "Warframe",
            ItemKind::Archwing => "Archwing",
            ItemKind::Necramech => "Necramech",
            ItemKind::Primary => "Primary",
            ItemKind::Secondary => "Secondary",
            ItemKind::Melee => "Melee",
            ItemKind::ArchGun => "Arch-Gun",
            ItemKind::ArchMelee => "Arch-Melee",
            ItemKind::Amp => "Amp",
            ItemKind::Companion => "Companion",
            ItemKind::CompanionWeapon => "Companion Weapon",
            ItemKind::KDrive => "K-Drive",
            ItemKind::Mod => "Mod",
            ItemKind::Arcane => "Arcane",
            ItemKind::Relic => "Relic",
            ItemKind::Resource => "Resource",
            ItemKind::Component => "Component",
            ItemKind::Blueprint => "Blueprint",
            ItemKind::Gear => "Gear",
            ItemKind::Key => "Key",
            ItemKind::Drone => "Extractor",
            ItemKind::Endo => "Endo",
            ItemKind::Other => "Other",
        }
    }

    /// Warframe-like gear earns 200 mastery per rank and needs 1000·r² affinity.
    pub fn is_frame_like(self) -> bool {
        matches!(
            self,
            ItemKind::Warframe | ItemKind::Archwing | ItemKind::Necramech | ItemKind::Companion | ItemKind::KDrive
        )
    }

    pub fn is_equipment(self) -> bool {
        matches!(
            self,
            ItemKind::Warframe
                | ItemKind::Archwing
                | ItemKind::Necramech
                | ItemKind::Primary
                | ItemKind::Secondary
                | ItemKind::Melee
                | ItemKind::ArchGun
                | ItemKind::ArchMelee
                | ItemKind::Amp
                | ItemKind::Companion
                | ItemKind::CompanionWeapon
                | ItemKind::KDrive
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemInfo {
    pub unique_name: String,
    pub name: String,
    pub description: String,
    pub kind: ItemKind,
    pub product_category: Option<String>,
    pub mastery_req: u32,
    pub ducats: Option<u32>,
    pub texture: Option<String>,
    /// Max mod/arcane rank.
    pub max_rank: Option<u32>,
    pub rarity: Option<String>,
    pub polarity: Option<String>,
    /// A mod's capacity cost at rank 0 (negative for auras, which add capacity).
    #[serde(default)]
    pub base_drain: Option<i32>,
    pub mod_type: Option<String>,
    pub compat_name: Option<String>,
    pub masterable: bool,
    /// Max equipment level (30, or 40 for Kuva/Tenet/Coda and Necramechs).
    pub max_level: u32,
    pub vaulted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ingredient {
    pub item_type: String,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recipe {
    pub unique_name: String,
    pub result_type: String,
    pub build_price: u64,
    pub build_time_secs: u64,
    pub num: u32,
    pub consume_on_use: bool,
    pub ingredients: Vec<Ingredient>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RelicEra {
    Lith,
    Meso,
    Neo,
    Axi,
    Requiem,
    Omnia,
    Other,
}

impl RelicEra {
    pub fn from_name(name: &str) -> Self {
        match name.split_whitespace().next().unwrap_or("") {
            "Lith" => RelicEra::Lith,
            "Meso" => RelicEra::Meso,
            "Neo" => RelicEra::Neo,
            "Axi" => RelicEra::Axi,
            "Requiem" => RelicEra::Requiem,
            "Omnia" => RelicEra::Omnia,
            _ => RelicEra::Other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            RelicEra::Lith => "Lith",
            RelicEra::Meso => "Meso",
            RelicEra::Neo => "Neo",
            RelicEra::Axi => "Axi",
            RelicEra::Requiem => "Requiem",
            RelicEra::Omnia => "Omnia",
            RelicEra::Other => "Other",
        }
    }

    pub const ALL: [RelicEra; 6] = [
        RelicEra::Lith,
        RelicEra::Meso,
        RelicEra::Neo,
        RelicEra::Axi,
        RelicEra::Requiem,
        RelicEra::Omnia,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Refinement {
    Intact,
    Exceptional,
    Flawless,
    Radiant,
}

impl Refinement {
    /// DE encodes refinement in the unique name: Bronze/Silver/Gold/Platinum.
    pub fn from_unique_name(unique: &str) -> (Self, &str) {
        for (suffix, r) in [
            ("Bronze", Refinement::Intact),
            ("Silver", Refinement::Exceptional),
            ("Gold", Refinement::Flawless),
            ("Platinum", Refinement::Radiant),
        ] {
            if let Some(base) = unique.strip_suffix(suffix) {
                return (r, base);
            }
        }
        (Refinement::Intact, unique)
    }

    pub fn label(self) -> &'static str {
        match self {
            Refinement::Intact => "Intact",
            Refinement::Exceptional => "Exceptional",
            Refinement::Flawless => "Flawless",
            Refinement::Radiant => "Radiant",
        }
    }

    /// Per-item drop chance for (common, uncommon, rare).
    pub fn chances(self) -> (f64, f64, f64) {
        match self {
            Refinement::Intact => (0.2533, 0.11, 0.02),
            Refinement::Exceptional => (0.2333, 0.13, 0.04),
            Refinement::Flawless => (0.20, 0.17, 0.06),
            Refinement::Radiant => (0.1667, 0.20, 0.10),
        }
    }

    pub const ALL: [Refinement; 4] = [
        Refinement::Intact,
        Refinement::Exceptional,
        Refinement::Flawless,
        Refinement::Radiant,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
}

impl Rarity {
    pub fn parse(s: &str) -> Self {
        match s {
            "RARE" => Rarity::Rare,
            "UNCOMMON" => Rarity::Uncommon,
            _ => Rarity::Common,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Rarity::Common => "Common",
            Rarity::Uncommon => "Uncommon",
            Rarity::Rare => "Rare",
        }
    }
    pub fn chance(self, refinement: Refinement) -> f64 {
        let (c, u, r) = refinement.chances();
        match self {
            Rarity::Common => c,
            Rarity::Uncommon => u,
            Rarity::Rare => r,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelicReward {
    pub unique_name: String,
    pub rarity: Rarity,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelicInfo {
    pub unique_name: String,
    /// "Axi A1"
    pub name: String,
    pub era: RelicEra,
    pub refinement: Refinement,
    /// Unique name without the refinement suffix; equal across refinements.
    pub family: String,
    pub rewards: Vec<RelicReward>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Region {
    pub id: String,
    pub name: String,
    pub system: String,
    pub mission_type: String,
    pub faction: String,
    pub min_level: u32,
    pub max_level: u32,
}

/// The part a modular item is known by: a kitgun's chamber or an amp's prism
/// (`…Barrel…`), a zaw's strike (`…Tip…`), a MOA's or hound's head, a K-drive's deck.
pub fn modular_identity(parts: &[String]) -> Option<&str> {
    ["Barrel", "Tip", "Head", "Deck"]
        .iter()
        .find_map(|key| parts.iter().find(|p| p.rsplit('/').next().is_some_and(|leaf| leaf.contains(key))))
        .map(String::as_str)
}

#[derive(Default)]
pub struct ItemDb {
    pub items: HashMap<String, ItemInfo>,
    pub recipes: HashMap<String, Recipe>,
    /// result uniqueName → recipe uniqueName
    pub recipe_by_result: HashMap<String, String>,
    pub relics: HashMap<String, RelicInfo>,
    pub regions: HashMap<String, Region>,
    /// Riven stat tables and weapon dispositions.
    pub rivens: super::riven_data::RivenTables,
    /// Items whose blueprint the Market sells (see `market_blueprints`).
    pub market_blueprints: std::collections::HashSet<String>,
    /// Mastery XP per star chart node tag (see `region_mastery`).
    pub node_mastery: HashMap<String, super::region_mastery::NodeMastery>,
    /// Base suits (`…BaseSuit`) in Helminth invigoration draw order.
    pub invigoration_suits: Vec<String>,
    /// Base suit → the warframe's name ("Frost").
    pub suit_names: HashMap<String, String>,
    /// Ability uniqueName → its name, for every Warframe ability.
    pub ability_names: HashMap<String, String>,
    /// Warframe uniqueName → its abilities in order (what a Helminth subsume
    /// replaces is named by index).
    pub suit_abilities: HashMap<String, Vec<String>>,
    /// Sigil uniqueName → texture. Sigils aren't items here (ExportFlavour isn't
    /// downloaded), but syndicate emblems are sigils.
    sigil_textures: HashMap<String, String>,
}

/// "<ARCHWING> Odonata Prime" → "Odonata Prime".
pub fn sanitize_name(name: &str) -> String {
    let mut out = name.trim();
    while let Some(rest) = out.strip_prefix('<') {
        match rest.find('>') {
            Some(end) => out = rest[end + 1..].trim_start(),
            None => break,
        }
    }
    // Some translated names keep a dash after their tag ("<…> - Nuée de Dards de Tau").
    let out = out.trim_start_matches(['-', ' ']).trim();
    // DE ships some names in capitals ("ADRA MUTAGEN"); show them in title case.
    let letters: Vec<char> = out.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() > 3 && letters.iter().all(|c| c.is_uppercase()) {
        return crate::config::game_tables::title_case(out);
    }
    out.to_string()
}

/// Modular parts that do not earn mastery themselves: only the Zaw strike, kitgun
/// chamber, amp prism, K-Drive deck and MOA/hound model count.
pub fn is_modular_component(unique: &str, name: &str) -> bool {
    const PART_DIRS: [&str; 6] = ["/Balance/", "/Clip/", "/Clips/", "/Handle/", "/Handles/", "/Grip/"];
    if PART_DIRS.iter().any(|d| unique.contains(d)) {
        return true;
    }
    if unique.contains("OperatorAmplifiers") && unique.contains("/Chassis/") {
        return true;
    }
    if unique.contains("PetParts/") {
        return !(name.ends_with(" Moa") || name.ends_with(" Hound"));
    }
    if unique.contains("/HoverboardParts/") {
        return !unique.ends_with("Deck");
    }
    false
}

/// Readable fallback from a Lotus path tail.
/// A beast companion's claws (Venari's included). DE's export lists none of
/// them; the game calls them all "Claws" and gives them one icon.
pub fn is_beast_claws(unique: &str) -> bool {
    unique.contains("PetWeapon")
}

/// Item art that is a white symbol rather than a picture: beast claws and the
/// exalted weapons DE draws with their ability's icon. A light theme has to tint it.
pub fn is_glyph_icon(url: &str) -> bool {
    url == crate::config::constants::BEAST_CLAWS_ICON || url.contains("/Interface/Icons/Abilities/")
}

pub fn fallback_name(unique: &str) -> String {
    if is_beast_claws(unique) {
        return "Claws".to_string();
    }
    let tail = unique.rsplit('/').next().unwrap_or(unique);
    split_camel(tail)
}

/// The Helminth's own abilities (warframe-public-export-plus `ExportAbilities`),
/// by the tail of their path under `/Lotus/Powersuits/PowersuitAbilities/`.
const HELMINTH_ABILITIES: [(&str, &str); 13] = [
    ("/HelminthEfficiencyAbility", "Energized Munitions"),
    ("/HelminthCompanionAbility", "Master's Summons"),
    ("/HelminthEnergyShareAbility", "Voracious Metastasis"),
    ("/HelminthHackAbility", "Perspicacity"),
    ("/HelminthMaxStatusAbility", "Sickening Pulse"),
    ("/HelminthProcBlockAbility", "Hideous Resistance"),
    ("/HelminthShieldArmorAbility", "Parasitic Armor"),
    ("/HelminthShieldsAbility", "Rebuild Shields"),
    ("/HelminthSpeedAbility", "Infested Mobility"),
    ("/HelminthStatusAbility", "Expedite Suffering"),
    ("/HelminthStrengthAbility", "Empower"),
    ("/HelminthStunAbility", "Marked for Death"),
    ("/HelminthTreasureAbility", "Golden Instinct"),
];

/// `/Lotus/StoreItems/Types/…` → `/Lotus/Types/…`
pub fn store_item_path(path: &str) -> String {
    path.replacen("/StoreItems/", "/", 1)
}

fn str_field(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_string)
}
fn u64_field(v: &Value, key: &str) -> Option<u64> {
    v.get(key).and_then(|x| x.as_u64().or_else(|| x.as_f64().map(|f| f as u64)))
}

fn kind_for(file: &str, category: Option<&str>) -> ItemKind {
    match (file, category.unwrap_or("")) {
        (_, "SpecialItems") => ItemKind::Other,
        ("ExportWarframes", "Suits") => ItemKind::Warframe,
        ("ExportWarframes", "SpaceSuits") => ItemKind::Archwing,
        ("ExportWarframes", "MechSuits") => ItemKind::Necramech,
        ("ExportWeapons", "LongGuns") => ItemKind::Primary,
        ("ExportWeapons", "Pistols") => ItemKind::Secondary,
        ("ExportWeapons", "Melee") => ItemKind::Melee,
        ("ExportWeapons", "SpaceGuns") => ItemKind::ArchGun,
        ("ExportWeapons", "SpaceMelee") => ItemKind::ArchMelee,
        ("ExportWeapons", "OperatorAmps") => ItemKind::Amp,
        ("ExportWeapons", "SentinelWeapons") => ItemKind::CompanionWeapon,
        ("ExportSentinels", "Sentinels" | "KubrowPets") => ItemKind::Companion,
        _ => ItemKind::Other,
    }
}

/// Builds an [`ItemDb`] one export manifest at a time, so only one parsed
/// manifest is in memory at once (all of them together peaked at ~75 MB).
/// Manifests must arrive in [`public_export::WANTED`](super::public_export::WANTED) order:
/// `ExportManifest` first (its textures go into every item), `ExportRecipes` after
/// the item manifests (blueprints are named after what they build).
#[derive(Default)]
pub struct ItemDbBuilder {
    db: ItemDb,
    /// uniqueName → texture path, from `ExportManifest`.
    textures: HashMap<String, String>,
}

impl ItemDbBuilder {
    /// Takes in manifest `file` (`ExportWeapons`, …), the parsed JSON of one export file.
    pub fn add(&mut self, file: &str, manifest: &Value) {
        let entries = |key: &str| array(manifest, key);
        match file {
            "ExportManifest" => self.add_textures(entries("Manifest")),
            "ExportWarframes" => {
                self.add_suits(entries(file));
                self.add_equipment(file, entries(file));
            }
            "ExportWeapons" => {
                self.db.rivens.add_weapons(entries(file));
                self.add_equipment(file, entries(file));
                for v in entries("ExportRailjackWeapons") {
                    self.add_item(v, ItemKind::Other);
                }
            }
            "ExportSentinels" => self.add_equipment(file, entries(file)),
            "ExportUpgrades" => {
                self.db.rivens.add_mods(entries(file));
                for v in entries(file) {
                    self.add_item(v, ItemKind::Mod);
                }
                // Railjack mods ("avionics") are mods like any other: Mods tab, rank,
                // card art. "Unfused Artifact" entries are the fusion-material templates.
                for v in entries("ExportAvionics") {
                    let template = v.get("name").and_then(Value::as_str) == Some("Unfused Artifact");
                    self.add_item(v, if template { ItemKind::Other } else { ItemKind::Mod });
                }
            }
            "ExportResources" => {
                for v in entries(file) {
                    let unique = v.get("uniqueName").and_then(Value::as_str).unwrap_or("");
                    let kind = if unique.contains("/Recipes/") || unique.contains("/WeaponParts/") {
                        ItemKind::Component
                    } else {
                        ItemKind::Resource
                    };
                    self.add_item(v, kind);
                }
            }
            "ExportGear" | "ExportKeys" | "ExportDrones" | "ExportFusionBundles" => {
                let kind = match file {
                    "ExportGear" => ItemKind::Gear,
                    "ExportKeys" => ItemKind::Key,
                    "ExportDrones" => ItemKind::Drone,
                    _ => ItemKind::Endo,
                };
                for v in entries(file) {
                    self.add_item(v, kind);
                }
            }
            "ExportRelicArcane" => self.add_relics_and_arcanes(entries(file)),
            "ExportRecipes" => self.add_recipes(entries(file)),
            "ExportRegions" => self.add_regions(entries(file)),
            _ => log::warn!("item db: unexpected manifest {file}"),
        }
    }

    pub fn finish(self) -> ItemDb {
        let db = self.db;
        log::info!(
            "item db: {} items, {} recipes, {} relics, {} nodes",
            db.items.len(),
            db.recipes.len(),
            db.relics.len(),
            db.regions.len()
        );
        db
    }

    fn add_textures(&mut self, entries: &[Value]) {
        self.textures = entries
            .iter()
            .filter_map(|v| Some((v.get("uniqueName")?.as_str()?.to_string(), v.get("textureLocation")?.as_str()?.to_string())))
            .collect();
        self.db.sigil_textures = self
            .textures
            .iter()
            .filter(|(u, _)| u.starts_with("/Lotus/Upgrades/Skins/Sigils/"))
            .map(|(u, t)| (u.clone(), t.clone()))
            .collect();
    }

    fn add_item(&mut self, v: &Value, kind: ItemKind) {
        let Some(unique) = str_field(v, "uniqueName") else { return };
        let raw_name = str_field(v, "name").unwrap_or_default();
        let name = if raw_name.trim().is_empty() {
            fallback_name(&unique)
        } else {
            sanitize_name(&raw_name)
        };
        let description = match v.get("description") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(lines)) => lines
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("\n"),
            // Mods carry their text per rank: the max rank's describes the mod.
            _ => v
                .get("levelStats")
                .and_then(Value::as_array)
                .and_then(|l| l.last()?.get("stats")?.as_array())
                .map(|stats| stats.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n"))
                .unwrap_or_default(),
        };
        let category = str_field(v, "productCategory");
        let max_rank = match kind {
            ItemKind::Mod => u64_field(v, "fusionLimit").map(|n| n as u32),
            ItemKind::Arcane => v
                .get("levelStats")
                .and_then(Value::as_array)
                .map(|a| a.len().saturating_sub(1) as u32),
            _ => None,
        };
        let masterable = kind.is_equipment()
            && v.get("excludeFromCodex") != Some(&Value::Bool(true))
            && !is_modular_component(&unique, &name);
        let max_level = u64_field(v, "maxLevelCap")
            .map(|n| n as u32)
            .unwrap_or_else(|| {
                let forty = kind == ItemKind::Necramech
                    || ["Kuva ", "Tenet ", "Coda "].iter().any(|p| name.starts_with(p))
                    || name == "Paracesis";
                if forty { 40 } else { 30 }
            });
        let info = ItemInfo {
            texture: self.textures.get(unique.as_str()).cloned(),
            ducats: u64_field(v, "primeSellingPrice").map(|n| n as u32),
            mastery_req: u64_field(v, "masteryReq").unwrap_or(0) as u32,
            rarity: str_field(v, "rarity"),
            polarity: str_field(v, "polarity"),
            base_drain: v.get("baseDrain").and_then(Value::as_i64).map(|d| d as i32),
            mod_type: str_field(v, "type"),
            compat_name: str_field(v, "compatName"),
            vaulted: v.get("vaulted").and_then(Value::as_bool).unwrap_or(false),
            unique_name: unique.clone(),
            name,
            description,
            kind,
            product_category: category,
            max_rank,
            masterable,
            max_level,
        };
        self.db.items.insert(unique, info);
    }

    /// Warframes, weapons and companions, filed by product category.
    fn add_equipment(&mut self, file: &str, entries: &[Value]) {
        for v in entries {
            let mut kind = kind_for(file, v.get("productCategory").and_then(Value::as_str));
            // DE files modular parts under "Pistols"; each masters as what it builds.
            // Only those: MOA guns and hound weapons share the pet paths but are
            // SentinelWeapons and master at weapon rate.
            if kind == ItemKind::Secondary
                && let Some(u) = v.get("uniqueName").and_then(Value::as_str)
            {
                if u.contains("/OperatorAmplifiers/") {
                    kind = ItemKind::Amp;
                } else if u.contains("/Friendly/Pets/") {
                    kind = ItemKind::Companion;
                } else if u.contains("/ModularMelee") {
                    kind = ItemKind::Melee;
                } else if u.contains("/HoverboardParts/") {
                    kind = ItemKind::KDrive;
                }
            }
            self.add_item(v, kind);
        }
    }

    /// Invigoration order, base warframe names and abilities.
    fn add_suits(&mut self, entries: &[Value]) {
        let db = &mut self.db;
        let suits: Vec<(&str, &str, &str)> = entries
            .iter()
            .filter_map(|v| {
                let s = |k: &str| v.get(k).and_then(Value::as_str);
                Some((s("productCategory")?, s("parentName")?, s("name").unwrap_or("")))
            })
            .collect();
        db.invigoration_suits = super::invigorations::suit_order(suits.iter().map(|(c, p, _)| (*c, *p)));
        for (category, parent, name) in &suits {
            // The base warframe's name: not a Prime or Umbra variant.
            if *category == "Suits" && !name.is_empty() && !name.contains("Prime") && !name.contains("Umbra") {
                db.suit_names.entry(parent.to_string()).or_insert_with(|| sanitize_name(name));
            }
        }

        for v in entries {
            let Some(suit) = v.get("uniqueName").and_then(Value::as_str) else { continue };
            let abilities: Vec<String> = v
                .get("abilities")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|a| {
                    let unique = a.get("abilityUniqueName")?.as_str()?;
                    db.ability_names.insert(unique.to_string(), sanitize_name(a.get("abilityName")?.as_str()?));
                    Some(unique.to_string())
                })
                .collect();
            if !abilities.is_empty() {
                db.suit_abilities.insert(suit.to_string(), abilities);
            }
        }
    }

    /// Relics and arcanes share one manifest; only relicRewards tells them apart.
    fn add_relics_and_arcanes(&mut self, entries: &[Value]) {
        for v in entries {
            let Some(rewards) = v.get("relicRewards").and_then(Value::as_array) else {
                self.add_item(v, ItemKind::Arcane);
                continue;
            };
            self.add_item(v, ItemKind::Relic);
            let Some(unique) = str_field(v, "uniqueName") else { continue };
            let (refinement, family) = Refinement::from_unique_name(&unique);
            let full = sanitize_name(&str_field(v, "name").unwrap_or_default());
            let name = full.strip_suffix(" Relic").unwrap_or(&full).to_string();
            let rewards = rewards
                .iter()
                .filter_map(|r| {
                    Some(RelicReward {
                        unique_name: store_item_path(r.get("rewardName")?.as_str()?),
                        rarity: Rarity::parse(r.get("rarity").and_then(Value::as_str).unwrap_or("")),
                        count: u64_field(r, "itemCount").unwrap_or(1) as u32,
                    })
                })
                .collect();
            self.db.relics.insert(
                unique.clone(),
                RelicInfo {
                    era: RelicEra::from_name(&name),
                    family: family.to_string(),
                    unique_name: unique,
                    name,
                    refinement,
                    rewards,
                },
            );
        }
    }

    fn add_recipes(&mut self, entries: &[Value]) {
        let db = &mut self.db;
        for v in entries {
            let (Some(unique), Some(result)) = (str_field(v, "uniqueName"), str_field(v, "resultType")) else {
                continue;
            };
            let ingredients = v
                .get("ingredients")
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .filter_map(|i| {
                            Some(Ingredient {
                                item_type: i.get("ItemType")?.as_str()?.to_string(),
                                count: u64_field(i, "ItemCount").unwrap_or(1) as u32,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let recipe = Recipe {
                unique_name: unique.clone(),
                result_type: result.clone(),
                build_price: u64_field(v, "buildPrice").unwrap_or(0),
                build_time_secs: u64_field(v, "buildTime").unwrap_or(0),
                num: u64_field(v, "num").unwrap_or(1) as u32,
                consume_on_use: v.get("consumeOnUse").and_then(Value::as_bool).unwrap_or(true),
                ingredients,
            };
            db.recipe_by_result.entry(result.clone()).or_insert_with(|| unique.clone());
            db.recipes.insert(unique.clone(), recipe);

            // Blueprints have no name in the export: derive it from the result.
            if !db.items.contains_key(&unique) {
                let result_name = db
                    .items
                    .get(&result)
                    .map(|i| i.name.clone())
                    .unwrap_or_else(|| fallback_name(&result).replace(" Component", ""));
                let info = ItemInfo {
                    unique_name: unique.clone(),
                    name: format!("{result_name} Blueprint"),
                    description: String::new(),
                    kind: ItemKind::Blueprint,
                    product_category: None,
                    mastery_req: 0,
                    ducats: u64_field(v, "primeSellingPrice").map(|n| n as u32),
                    texture: self.textures.get(unique.as_str()).or_else(|| self.textures.get(result.as_str())).cloned(),
                    max_rank: None,
                    rarity: None,
                    polarity: None,
                    base_drain: None,
                    mod_type: None,
                    compat_name: None,
                    masterable: false,
                    max_level: 0,
                    vaulted: false,
                };
                db.items.insert(unique, info);
            }
        }
    }

    fn add_regions(&mut self, entries: &[Value]) {
        for v in entries {
            let Some(id) = str_field(v, "uniqueName") else { continue };
            let mission_type = v.get("missionIndex").and_then(Value::as_i64).and_then(game_tables::mission_index_label);
            self.db.regions.insert(
                id.clone(),
                Region {
                    // Some names come in capitals ("VOID CASCADE"), like item names.
                    name: str_field(v, "name").map_or_else(|| id.clone(), |n| sanitize_name(&n)),
                    system: str_field(v, "systemName").map(|n| sanitize_name(&n)).unwrap_or_default(),
                    mission_type: mission_type.unwrap_or_default(),
                    faction: game_tables::faction_index_label(v.get("factionIndex").and_then(Value::as_i64).unwrap_or(-1))
                        .to_string(),
                    min_level: u64_field(v, "minEnemyLevel").unwrap_or(0) as u32,
                    max_level: u64_field(v, "maxEnemyLevel").unwrap_or(0) as u32,
                    id,
                },
            );
        }
    }
}

impl ItemDb {
    pub fn get(&self, unique: &str) -> Option<&ItemInfo> {
        self.items.get(unique)
    }

    pub fn name(&self, unique: &str) -> String {
        self.items
            .get(unique)
            .map(|i| i.name.clone())
            .unwrap_or_else(|| fallback_name(unique))
    }

    /// Item and ability names in another language, keyed by the names this database shows
    /// ("Saryn Prime Neuroptics" → "Зарина-прайм: нейроптика"), from `local`: that
    /// language's export names by uniqueName ([`super::public_export::load_names`]).
    /// The export names no blueprints and no sets, so those are `blueprint` and `set`
    /// applied to the local name of what they build.
    pub fn translated_names(
        &self,
        local: &HashMap<String, String>,
        blueprint: impl Fn(&str) -> String,
        set: impl Fn(&str) -> String,
    ) -> HashMap<String, String> {
        let local_name = |unique: &str| local.get(unique).map(|n| sanitize_name(n));
        let mut out = HashMap::new();
        for (unique, info) in &self.items {
            let name = if info.kind == ItemKind::Blueprint {
                self.recipes.get(unique).and_then(|r| local_name(&r.result_type)).map(|n| blueprint(&n))
            } else {
                local_name(unique)
            };
            let Some(name) = name else { continue };
            // A set's word is translated even where the item keeps its English name.
            if info.kind.is_equipment() {
                out.insert(format!("{} Set", info.name), set(&name));
            }
            out.insert(info.name.clone(), name);
        }
        for (unique, english) in &self.ability_names {
            if let Some(name) = local_name(unique) {
                out.entry(english.clone()).or_insert(name);
            }
        }
        out.retain(|english, local| english != local);
        out
    }

    /// What a modular item (kitgun, zaw, amp, MOA, hound, K-drive) is called in
    /// game. DE gives them one generic type each ("LotusModularWeapon"), so the
    /// name comes from the part that identifies it (see [`modular_identity`]).
    pub fn modular_name(&self, parts: &[String]) -> Option<String> {
        let name = &self.items.get(modular_identity(parts)?)?.name;
        Some(match name.strip_suffix(" Prism") {
            Some(stem) => format!("{stem} Amp"),
            None => name.clone(),
        })
    }

    /// Framed wiki card for mods/arcanes (and a few overrides), else DE's texture.
    pub fn image_url(&self, unique: &str) -> Option<String> {
        let info = self.items.get(unique);
        if info.is_none() && is_beast_claws(unique) {
            return Some(crate::config::constants::BEAST_CLAWS_ICON.to_string());
        }
        let card = matches!(info.map(|i| i.kind), Some(ItemKind::Mod | ItemKind::Arcane));
        super::wiki_art::card_art_url(unique, info.map(|i| i.name.as_str()).unwrap_or(""), card).or_else(|| {
            info.and_then(|i| i.texture.as_deref()).map(|t| format!("{PUBLIC_EXPORT_IMAGE_BASE}{t}"))
        })
    }

    /// An ability's name: a Warframe's from the export, the Helminth's own
    /// from [`HELMINTH_ABILITIES`] (DE's export has no Helminth suit).
    pub fn ability_name(&self, unique: &str) -> String {
        self.ability_names
            .get(unique)
            .cloned()
            .or_else(|| HELMINTH_ABILITIES.iter().find(|(u, _)| unique.ends_with(u)).map(|(_, n)| n.to_string()))
            .unwrap_or_else(|| fallback_name(unique).trim_end_matches(" Ability").to_string())
    }

    /// Emblem image for a syndicate (see [`game_tables::syndicate_emblem`]).
    pub fn syndicate_emblem_url(&self, tag: &str) -> Option<String> {
        let sigil = crate::config::game_tables::syndicate_emblem(tag)?;
        self.sigil_textures.get(&sigil).map(|t| format!("{PUBLIC_EXPORT_IMAGE_BASE}{t}"))
    }

    pub fn recipe_for_result(&self, result: &str) -> Option<&Recipe> {
        self.recipe_by_result.get(result).and_then(|r| self.recipes.get(r))
    }

    /// "Galatea (Neptune)"
    pub fn node_label(&self, node: &str) -> String {
        match self.regions.get(node) {
            Some(r) if !r.system.is_empty() => format!("{} ({})", r.name, r.system),
            Some(r) => r.name.clone(),
            // Railjack nodes are missing from ExportRegions.
            None => match crate::config::game_tables::railjack_node(node) {
                Some((name, proxima)) => format!("{name} ({proxima})"),
                None => match node.strip_prefix("CrewBattleNode") {
                    Some(n) => format!("Railjack Node {n}"),
                    None => node.to_string(),
                },
            },
        }
    }

    /// Case-insensitive substring search, prefix matches first.
    /// Items whose name, or its `shown` form (the interface language's), contains `query`.
    pub fn search(&self, query: &str, limit: usize, shown: impl Fn(&str) -> String) -> Vec<&ItemInfo> {
        let q = query.trim().to_lowercase();
        if q.len() < 2 {
            return Vec::new();
        }
        let mut hits: Vec<(&ItemInfo, bool)> = self
            .items
            .values()
            .filter(|i| i.kind != ItemKind::Other)
            .filter_map(|i| {
                let names = [i.name.to_lowercase(), shown(&i.name).to_lowercase()];
                names.iter().any(|n| n.contains(&q)).then(|| (i, names.iter().any(|n| n.starts_with(&q))))
            })
            .collect();
        hits.sort_by_key(|(i, prefix)| (!prefix, i.name.len(), i.name.clone()));
        let mut hits: Vec<&ItemInfo> = hits.into_iter().map(|(i, _)| i).collect();
        hits.dedup_by(|a, b| a.name == b.name && a.kind == b.kind);
        hits.truncate(limit);
        hits
    }

    /// Relic families (intact unique names) that contain `unique` as a reward.
    pub fn relics_dropping(&self, unique: &str) -> Vec<(&RelicInfo, Rarity)> {
        let mut out: Vec<(&RelicInfo, Rarity)> = self
            .relics
            .values()
            .filter(|r| r.refinement == Refinement::Intact)
            .filter_map(|r| {
                r.rewards
                    .iter()
                    .find(|w| w.unique_name == unique)
                    .map(|w| (r, w.rarity))
            })
            .collect();
        out.sort_by(|a, b| (a.0.era, &a.0.name).cmp(&(b.0.era, &b.0.name)));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beast_claws_share_a_name_and_icon() {
        let db = ItemDb::default();
        for claws in ["/Lotus/Types/Friendly/Pets/BeastWeapons/SmeetaPetWeapon", "/Lotus/Types/Friendly/Pets/CatbrowPetWeapons/VenariPrimePetWeapon"] {
            assert_eq!(db.name(claws), "Claws");
            assert_eq!(db.image_url(claws).as_deref(), Some(crate::config::constants::BEAST_CLAWS_ICON));
        }
        assert_eq!(db.name("/Lotus/Types/Sentinels/SentinelWeapons/Gremlin"), "Gremlin");
    }

    #[test]
    fn ability_names() {
        let mut db = ItemDb::default();
        db.ability_names.insert("/Lotus/Powersuits/Trinity/Abilities/WellOfLifeAbility".into(), "Well of Life".into());
        assert_eq!(db.ability_name("/Lotus/Powersuits/Trinity/Abilities/WellOfLifeAbility"), "Well of Life");
        assert_eq!(db.ability_name("/Lotus/Powersuits/PowersuitAbilities/HelminthStunAbility"), "Marked for Death");
    }

    #[test]
    fn names() {
        assert_eq!(sanitize_name("<ARCHWING> Odonata Prime"), "Odonata Prime");
        assert_eq!(sanitize_name("ADRA MUTAGEN"), "Adra Mutagen");
        assert_eq!(sanitize_name("MK1-Braton"), "MK1-Braton");
        assert_eq!(sanitize_name("<ARCHWING> - Nuée de Dards"), "Nuée de Dards");
        assert_eq!(fallback_name("/Lotus/Types/Items/MiscItems/OrokinCell"), "Orokin Cell");
        assert_eq!(
            store_item_path("/Lotus/StoreItems/Types/Recipes/X"),
            "/Lotus/Types/Recipes/X"
        );
    }

    #[test]
    fn modular_components() {
        assert!(is_modular_component("/Lotus/Weapons/Ostron/Melee/ModularMelee01/Handle/HandleOne", "Peye"));
        assert!(!is_modular_component("/Lotus/Weapons/Ostron/Melee/ModularMelee01/Tip/TipOne", "Balla"));
        assert!(is_modular_component("/Lotus/Weapons/Corpus/OperatorAmplifiers/Set1/Chassis/CorpAmpSet1ChassisPartA", "Exard Scaffold"));
        assert!(!is_modular_component("/Lotus/Weapons/Corpus/OperatorAmplifiers/Set1/Barrel/CorpAmpSet1BarrelPartA", "Cantic Prism"));
        assert!(is_modular_component("/Lotus/Types/Friendly/Pets/MoaPets/MoaPetParts/MoaPetEngineLehan", "Lehan Core"));
        assert!(!is_modular_component("/Lotus/Types/Friendly/Pets/MoaPets/MoaPetParts/MoaPetHeadOloro", "Oloro Moa"));
    }

    #[test]
    fn translated_names_cover_blueprints_and_sets() {
        // In WANTED order, as the builder needs: recipes after the items they build.
        let files = [
            (
                "ExportWarframes",
                serde_json::json!({"ExportWarframes": [{
                    "uniqueName": "/Saryn", "name": "Saryn Prime", "productCategory": "Suits", "parentName": "/Base",
                    "abilities": [{"abilityUniqueName": "/Miasma", "abilityName": "Miasma"}]
                }]}),
            ),
            (
                "ExportResources",
                serde_json::json!({"ExportResources": [{"uniqueName": "/Recipes/Helmet", "name": "Saryn Prime Neuroptics"}]}),
            ),
            (
                "ExportRecipes",
                serde_json::json!({"ExportRecipes": [{"uniqueName": "/Recipes/HelmetBp", "resultType": "/Recipes/Helmet"}]}),
            ),
        ];
        let mut builder = ItemDbBuilder::default();
        for (file, manifest) in &files {
            builder.add(file, manifest);
        }
        let db = builder.finish();
        let local = HashMap::from([
            ("/Saryn".to_string(), "Зарина-прайм".to_string()),
            ("/Recipes/Helmet".to_string(), "Зарина-прайм: нейроптика".to_string()),
            ("/Miasma".to_string(), "Міазми".to_string()),
        ]);
        let names = db.translated_names(&local, |n| format!("{n} (креслення)"), |n| format!("Набір {n}"));
        assert_eq!(names["Saryn Prime"], "Зарина-прайм");
        assert_eq!(names["Saryn Prime Set"], "Набір Зарина-прайм");
        assert_eq!(names["Saryn Prime Neuroptics"], "Зарина-прайм: нейроптика");
        assert_eq!(names["Saryn Prime Neuroptics Blueprint"], "Зарина-прайм: нейроптика (креслення)");
        assert!(!names.contains_key("Saryn Prime Neuroptics Set"), "a part is not sold as a set");
        assert_eq!(names["Miasma"], "Міазми");
    }

    #[test]
    fn refinement_suffix() {
        let (r, base) = Refinement::from_unique_name("/Lotus/Types/Game/Projections/T4VoidProjectionXakuPrimeDGold");
        assert_eq!(r, Refinement::Flawless);
        assert!(base.ends_with("XakuPrimeD"));
    }
}
