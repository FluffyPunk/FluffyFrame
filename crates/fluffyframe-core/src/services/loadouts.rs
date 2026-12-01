//! Loadout presets: the arsenal loadouts saved in the inventory (`LoadOutPresets`),
//! resolved to the gear each one equips and the mod config it uses.
//!
//! A preset only stores item ids and a config index per slot; the mods, forma
//! polarities and archon shards live on the items themselves. The game keeps the
//! companion of a loadout in a parallel list (`SENTINEL`), at the same index as
//! its `NORMAL` preset, so the two are joined here.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::inventory::{ArchonShard, EQUIPMENT_COLLECTIONS, modular_parts, parse_shards, upgrade_rank};
use super::item_database::{ItemDb, modular_identity};
use super::rivens::{self, OwnedRiven};

/// Gear slot of a loadout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoadoutSlot {
    Warframe,
    Primary,
    Secondary,
    Melee,
    Archgun,
    /// A Warframe's exalted weapon with modding: a gun, or a melee without a
    /// stance slot (Whipclaw, Shadow Clones…). Exilus at 8, arcane at 9.
    Exalted,
    /// An exalted melee with a stance slot (Iron Staff, Diwata…): melee layout.
    ExaltedMelee,
    Companion,
    /// A beast companion's claws: mods, then the posture (stance) at 8.
    CompanionWeapon,
}

impl LoadoutSlot {
    pub fn label(self) -> &'static str {
        match self {
            Self::Warframe => "Warframe",
            Self::Primary => "Primary",
            Self::Secondary => "Secondary",
            Self::Melee => "Melee",
            Self::Archgun => "Archgun",
            Self::Exalted | Self::ExaltedMelee => "Exalted weapon",
            Self::Companion => "Companion",
            Self::CompanionWeapon => "Companion weapon",
        }
    }

    /// What an upgrade slot holds, by DE's index in a config's `Upgrades`
    /// (normal mods first, then the special slots, then arcanes).
    pub fn role(self, index: usize) -> SlotRole {
        match (self, index) {
            (_, 0..=7) | (Self::Companion, 8 | 9) => SlotRole::Mod,
            (Self::Warframe, 8) => SlotRole::Aura,
            (Self::Melee | Self::ExaltedMelee | Self::CompanionWeapon, 8) => SlotRole::Stance,
            (Self::Warframe | Self::Melee | Self::ExaltedMelee, 9) | (Self::Primary | Self::Secondary | Self::Exalted, 8) => {
                SlotRole::Exilus
            }
            _ => SlotRole::Arcane,
        }
    }
}

/// Kind of upgrade slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotRole {
    Mod,
    Aura,
    Stance,
    Exilus,
    Arcane,
}

impl SlotRole {
    pub fn label(self) -> &'static str {
        match self {
            Self::Mod => "Mod",
            Self::Aura => "Aura",
            Self::Stance => "Stance",
            Self::Exilus => "Exilus",
            Self::Arcane => "Arcane",
        }
    }
}

/// A mod or arcane in a slot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlottedMod {
    pub unique_name: String,
    pub rank: u32,
    /// The riven's rolls when the slot holds one.
    #[serde(default)]
    pub riven: Option<OwnedRiven>,
}

/// One item of a preset with the config it is equipped with.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadoutItem {
    pub slot: LoadoutSlot,
    pub unique_name: String,
    pub collection: String,
    /// Config (A, B, C…) the preset equips.
    pub config: usize,
    pub config_name: Option<String>,
    /// Upgrade slots in DE's order (see [`LoadoutSlot::role`]); `None` is empty.
    pub upgrades: Vec<Option<SlottedMod>>,
    /// Slot polarities DE records, DE slot index → `AP_*`. Only re-polarized
    /// slots on some items, every slot (innate ones too) on others, so this is
    /// no forma count (see [`LoadoutItem::forma`]); missing slots keep their innate polarity.
    pub polarities: Vec<(usize, String)>,
    /// Forma applied (DE's `Polarized`).
    #[serde(default)]
    pub forma: u32,
    pub shards: Vec<ArchonShard>,
    /// Orokin Reactor / Catalyst installed (double mod capacity).
    pub potato: bool,
    /// Parts of a modular weapon (kitgun, zaw); empty otherwise.
    #[serde(default)]
    pub modular_parts: Vec<String>,
    /// Incarnon perk picked per evolution (0-based), from evolution I; empty
    /// when the weapon has no Incarnon form.
    #[serde(default)]
    pub incarnon: Vec<u32>,
}

impl LoadoutItem {
    /// Name as the game shows it (modular weapons by their parts).
    pub fn name(&self, db: &ItemDb) -> String {
        db.modular_name(&self.modular_parts).unwrap_or_else(|| db.name(&self.unique_name))
    }

    /// Item whose art stands for this one.
    pub fn image_unique(&self) -> &str {
        modular_identity(&self.modular_parts).unwrap_or(&self.unique_name)
    }

    /// Slots polarized with forma (an `AP_UNIVERSAL` slot had its polarity removed).
    pub fn forma_count(&self) -> usize {
        self.forma as usize
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadoutPreset {
    /// Position in the arsenal's loadout list.
    pub index: usize,
    /// The player's name for it; DE leaves unnamed presets out.
    pub name: Option<String>,
    pub favorite: bool,
    /// Focus school (`AP_ATTACK` …) the preset selects.
    pub focus: Option<String>,
    pub items: Vec<LoadoutItem>,
}

/// Focus school name for a preset's `FocusSchool` polarity code.
pub fn focus_label(code: &str) -> Option<&'static str> {
    Some(match code {
        "AP_ATTACK" => "Madurai",
        "AP_DEFENSE" => "Vazarin",
        "AP_TACTIC" => "Naramon",
        "AP_POWER" => "Zenurik",
        "AP_WARD" => "Unairu",
        _ => return None,
    })
}

const NORMAL_SLOTS: &[(&str, LoadoutSlot)] = &[
    ("s", LoadoutSlot::Warframe),
    ("l", LoadoutSlot::Primary),
    ("p", LoadoutSlot::Secondary),
    ("m", LoadoutSlot::Melee),
    ("h", LoadoutSlot::Archgun),
    ("a", LoadoutSlot::Exalted),
];

/// Stance mods (and beast postures) live under these folders.
fn is_stance(unique: &str) -> bool {
    unique.contains("/MeleeTrees/") || unique.contains("/Stances/")
}

fn oid(v: &Value) -> Option<&str> {
    v.get("$oid").and_then(Value::as_str)
}

/// One config slot: a ranked upgrade's id, an unranked mod's path, or "" (empty).
fn resolve_upgrade(entry: &Value, ranked: &HashMap<&str, SlottedMod>) -> Option<SlottedMod> {
    let s = entry.as_str().filter(|s| !s.is_empty())?;
    if s.starts_with('/') {
        return Some(SlottedMod { unique_name: s.to_string(), rank: 0, riven: None });
    }
    ranked.get(s).cloned()
}

fn item(
    slot: LoadoutSlot,
    pick: &Value,
    gear: &HashMap<&str, (&str, &Value)>,
    ranked: &HashMap<&str, SlottedMod>,
) -> Option<LoadoutItem> {
    let (collection, entry) = gear.get(pick.get("ItemId").and_then(oid)?)?;
    let unique = entry.get("ItemType").and_then(Value::as_str)?;
    let config = pick.get("mod").and_then(Value::as_u64).unwrap_or(0) as usize;
    let cfg = entry.get("Configs").and_then(|c| c.get(config));
    let upgrades: Vec<Option<SlottedMod>> = cfg
        .and_then(|c| c.get("Upgrades"))
        .and_then(Value::as_array)
        .map(|u| u.iter().map(|e| resolve_upgrade(e, ranked)).collect())
        .unwrap_or_default();
    // DE trims trailing empty slots, so a stance-slot exalted shows itself by a
    // stance at 8 or by reaching its arcane at 10.
    let slot = match slot {
        LoadoutSlot::Exalted
            if upgrades.len() > 10 || upgrades.get(8).and_then(Option::as_ref).is_some_and(|m| is_stance(&m.unique_name)) =>
        {
            LoadoutSlot::ExaltedMelee
        }
        slot => slot,
    };
    let mut polarities: Vec<(usize, String)> = entry
        .get("Polarity")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p.get("Slot")?.as_u64()? as usize, p.get("Value")?.as_str()?.to_string())))
        .collect();
    polarities.sort();
    Some(LoadoutItem {
        slot,
        unique_name: unique.to_string(),
        collection: collection.to_string(),
        config,
        config_name: cfg.and_then(|c| c.get("Name")).and_then(Value::as_str).filter(|n| !n.is_empty()).map(str::to_string),
        upgrades,
        polarities,
        forma: entry.get("Polarized").and_then(Value::as_u64).unwrap_or(0) as u32,
        shards: parse_shards(entry).into_iter().flatten().collect(),
        // `Features` bit 0 is the reactor/catalyst.
        potato: entry.get("Features").and_then(Value::as_u64).is_some_and(|f| f & 1 != 0),
        modular_parts: modular_parts(entry),
        // One digit per unlocked evolution: the perk picked there.
        incarnon: entry.get("SkillTree").and_then(Value::as_str).unwrap_or("").chars().filter_map(|c| c.to_digit(10)).collect(),
    })
}

/// Presets from an unwrapped inventory root, in arsenal order; empty ones are left out.
pub fn parse(root: &Value) -> Vec<LoadoutPreset> {
    let Some(presets) = root.get("LoadOutPresets") else { return Vec::new() };
    let list = |key: &str| presets.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);

    let mut ranked: HashMap<&str, SlottedMod> = HashMap::new();
    for u in root.get("Upgrades").and_then(Value::as_array).into_iter().flatten() {
        if let (Some(id), Some(t)) = (u.get("ItemId").and_then(oid), u.get("ItemType").and_then(Value::as_str)) {
            let riven = if rivens::is_riven_type(t) { rivens::parse_owned(u) } else { None };
            ranked.insert(id, SlottedMod { unique_name: t.to_string(), rank: upgrade_rank(u).unwrap_or(0), riven });
        }
    }
    let mut gear: HashMap<&str, (&str, &Value)> = HashMap::new();
    // Exalted weapons and beast claws are `SpecialItems`, not equipment of their own.
    for collection in EQUIPMENT_COLLECTIONS.iter().chain(&["SpecialItems"]) {
        for e in root.get(*collection).and_then(Value::as_array).into_iter().flatten() {
            if let Some(id) = e.get("ItemId").and_then(oid) {
                gear.insert(id, (collection, e));
            }
        }
    }

    let companions = list("SENTINEL");
    list("NORMAL")
        .iter()
        .enumerate()
        .filter_map(|(index, p)| {
            let mut items: Vec<LoadoutItem> = NORMAL_SLOTS
                .iter()
                .filter_map(|(key, slot)| item(*slot, p.get(*key)?, &gear, &ranked))
                .collect();
            let companion = companions.get(index);
            if let Some(pick) = companion.and_then(|c| c.get("s")) {
                items.extend(item(LoadoutSlot::Companion, pick, &gear, &ranked));
            }
            if let Some(pick) = companion.and_then(|c| c.get("b")) {
                items.extend(item(LoadoutSlot::CompanionWeapon, pick, &gear, &ranked));
            }
            (!items.is_empty()).then(|| LoadoutPreset {
                index,
                name: p.get("n").and_then(Value::as_str).filter(|n| !n.is_empty()).map(str::to_string),
                favorite: p.get("Favorite").and_then(Value::as_bool).unwrap_or(false),
                focus: p.get("FocusSchool").and_then(Value::as_str).map(str::to_string),
                items,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "Upgrades": [{"ItemType": "/Lotus/Upgrades/Mods/Warframe/AvatarHealthMaxMod", "UpgradeFingerprint": "{\"lvl\":8}", "ItemId": {"$oid": "u1"}}],
        "Suits": [{"ItemType": "/Lotus/Powersuits/BrokenFrame/XakuPrime", "ItemId": {"$oid": "f1"},
                   "Polarity": [{"Slot": 3, "Value": "AP_ATTACK"}, {"Slot": 2, "Value": "AP_ATTACK"}], "Polarized": 1,
                   "Configs": [{}, {"Name": "Tank", "Upgrades": ["u1", "", "/Lotus/Upgrades/Mods/Warframe/Raw", "gone"]}],
                   "ArchonCrystalUpgrades": [{"UpgradeType": "/Lotus/Upgrades/Invigorations/ArchonCrystalUpgrades/ArchonCrystalUpgradeWarframeArmor", "Color": "ACC_YELLOW"}, {}]}],
        "KubrowPets": [{"ItemType": "/Lotus/Types/Game/CatbrowPet/CheshireCatbrowPetPowerSuit", "ItemId": {"$oid": "k1"}}],
        "SpecialItems": [{"ItemType": "/Lotus/Powersuits/MonkeyKing/WukongPrimeStaff", "ItemId": {"$oid": "x1"},
                          "Configs": [{"Upgrades": ["", "", "", "", "", "", "", "", "/Lotus/Weapons/Tenno/Melee/MeleeTrees/StaffCmbOneMeleeTree"]}]},
                         {"ItemType": "/Lotus/Types/Friendly/Pets/CatbrowPetWeapon", "ItemId": {"$oid": "c1"}}],
        "LoadOutPresets": {
            "NORMAL": [{"n": "Main", "Favorite": true, "FocusSchool": "AP_ATTACK",
                        "s": {"ItemId": {"$oid": "f1"}, "mod": 1}, "l": {"ItemId": {"$oid": "000000000000000000000001"}},
                        "a": {"ItemId": {"$oid": "x1"}}},
                       {"s": {"ItemId": {"$oid": "000000000000000000000001"}}}],
            "SENTINEL": [{"s": {"ItemId": {"$oid": "k1"}, "mod": 0}, "b": {"ItemId": {"$oid": "c1"}}}]
        }
    }"#;

    #[test]
    fn resolves_presets_with_their_configs() {
        let root: Value = serde_json::from_str(SAMPLE).unwrap();
        let presets = parse(&root);
        assert_eq!(presets.len(), 1, "an empty preset is left out");
        let p = &presets[0];
        assert_eq!((p.name.as_deref(), p.favorite, p.focus.as_deref()), (Some("Main"), true, Some("AP_ATTACK")));
        assert_eq!(
            p.items.iter().map(|i| i.slot).collect::<Vec<_>>(),
            [LoadoutSlot::Warframe, LoadoutSlot::ExaltedMelee, LoadoutSlot::Companion, LoadoutSlot::CompanionWeapon],
            "the staff's stance gives it the melee layout"
        );

        let frame = &p.items[0];
        assert_eq!((frame.config, frame.config_name.as_deref()), (1, Some("Tank")));
        let slot = |i: usize| frame.upgrades[i].as_ref().map(|m| (m.unique_name.as_str(), m.rank));
        assert_eq!(slot(0), Some(("/Lotus/Upgrades/Mods/Warframe/AvatarHealthMaxMod", 8)));
        assert_eq!(slot(1), None);
        assert_eq!(slot(2), Some(("/Lotus/Upgrades/Mods/Warframe/Raw", 0)));
        assert_eq!(slot(3), None, "an id missing from Upgrades is empty");
        assert_eq!(frame.polarities, [(2, "AP_ATTACK".to_string()), (3, "AP_ATTACK".to_string())]);
        assert_eq!(frame.shards.len(), 1);
        assert_eq!(frame.forma_count(), 1, "forma come from Polarized, not the polarity list");
    }

    #[test]
    fn slot_roles_follow_the_game_layout() {
        assert_eq!(LoadoutSlot::Warframe.role(8), SlotRole::Aura);
        assert_eq!(LoadoutSlot::Warframe.role(11), SlotRole::Arcane);
        assert_eq!(LoadoutSlot::Melee.role(8), SlotRole::Stance);
        assert_eq!(LoadoutSlot::Primary.role(8), SlotRole::Exilus);
        assert_eq!(LoadoutSlot::Primary.role(9), SlotRole::Arcane);
        assert_eq!(LoadoutSlot::Archgun.role(8), SlotRole::Arcane);
        assert_eq!(LoadoutSlot::Companion.role(9), SlotRole::Mod);
    }
}
