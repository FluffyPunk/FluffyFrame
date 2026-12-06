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
use super::item_database::{ItemDb, is_beast_claws, modular_identity};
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
    /// A sentinel's, MOA's or hound's weapon: eight mods.
    RoboticWeapon,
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
            Self::CompanionWeapon | Self::RoboticWeapon => "Companion weapon",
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

/// Where a slot type's upgrades sit on the in-game mod screen: special slots
/// (aura, stance, exilus) above, then the mod grid, then arcanes; by DE index.
pub struct SlotLayout {
    pub special: &'static [usize],
    pub mods: usize,
    pub arcanes: &'static [usize],
}

impl LoadoutSlot {
    pub fn layout(self) -> SlotLayout {
        let (special, mods, arcanes): (&'static [usize], usize, &'static [usize]) = match self {
            Self::Warframe => (&[8, 9], 8, &[10, 11]),
            Self::Melee | Self::ExaltedMelee => (&[8, 9], 8, &[10]),
            Self::Primary | Self::Secondary | Self::Exalted => (&[8], 8, &[9]),
            Self::Archgun => (&[], 8, &[8, 9]),
            Self::Companion => (&[], 10, &[]),
            Self::CompanionWeapon => (&[8], 8, &[]),
            Self::RoboticWeapon => (&[], 8, &[]),
        };
        SlotLayout { special, mods, arcanes }
    }
}

/// How a mod's polarity sits with its slot's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolarityFit {
    /// The slot has no polarity (`AP_UNIVERSAL`: none, or removed with forma).
    Neutral,
    Match,
    Mismatch,
}

/// What a mod costs in its slot: its capacity drain at `rank` (base + rank),
/// halved on a matching polarity and 25% more on a different one. Auras
/// (negative base) add capacity instead: doubled on a match, 25% less on a
/// different polarity. An Omni slot (`AP_ANY`) matches every mod. Positive is
/// capacity spent, negative capacity added.
pub fn mod_drain(base: i32, rank: u32, mod_polarity: Option<&str>, slot_polarity: Option<&str>) -> (i32, PolarityFit) {
    let fit = match (mod_polarity, slot_polarity) {
        (_, Some("AP_ANY")) => PolarityFit::Match,
        (_, None | Some("AP_UNIVERSAL")) | (None, _) => PolarityFit::Neutral,
        (Some(m), Some(s)) if m == s => PolarityFit::Match,
        _ => PolarityFit::Mismatch,
    };
    let rank = rank as i32;
    let drain = if base < 0 {
        let capacity = -base + rank;
        -match fit {
            PolarityFit::Neutral => capacity,
            PolarityFit::Match => capacity * 2,
            PolarityFit::Mismatch => (capacity as f32 * 0.75).round() as i32,
        }
    } else {
        let cost = base + rank;
        match fit {
            PolarityFit::Neutral => cost,
            PolarityFit::Match => (cost + 1) / 2,
            PolarityFit::Mismatch => (cost as f32 * 1.25).round() as i32,
        }
    };
    (drain, fit)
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
    /// A Warframe config's Helminth subsume.
    #[serde(default)]
    pub subsume: Option<Subsume>,
}

/// An ability infused with the Helminth, over one of the Warframe's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Subsume {
    /// The infused ability's uniqueName (see `ItemDb::ability_name`).
    pub ability: String,
    /// Which of the Warframe's abilities (0-based) it replaces.
    pub replaces: usize,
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
    // Up to three exalted slots: Titania's Dex Pixia and Diwata, Khora's
    // Venari, Venari's claws and Whipclaw.
    ("a", LoadoutSlot::Exalted),
    ("b", LoadoutSlot::Exalted),
    ("c", LoadoutSlot::Exalted),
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
    // An exalted slot can hold a companion (Venari) or its claws, modded like
    // any companion. DE trims trailing empty slots, so a stance-slot exalted
    // shows itself by a stance at 8 or by reaching its arcane at 10.
    let slot = match slot {
        LoadoutSlot::Exalted if unique.ends_with("PowerSuit") => LoadoutSlot::Companion,
        LoadoutSlot::Exalted if is_beast_claws(unique) => LoadoutSlot::CompanionWeapon,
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
        subsume: cfg.and_then(|c| c.get("AbilityOverride")).and_then(|o| {
            Some(Subsume { ability: o.get("Ability")?.as_str()?.to_string(), replaces: o.get("Index")?.as_u64()? as usize })
        }),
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
            if let Some(companion) = companions.get(index).and_then(|c| item(LoadoutSlot::Companion, c.get("s")?, &gear, &ranked)) {
                // The preset keeps both weapon picks (`b` claws, `l` robotic)
                // after the companion is swapped; only the one its kind uses is equipped.
                let (key, slot) = match companion.collection.as_str() {
                    "KubrowPets" => ("b", LoadoutSlot::CompanionWeapon),
                    _ => ("l", LoadoutSlot::RoboticWeapon),
                };
                let weapon = companions[index].get(key).and_then(|pick| item(slot, pick, &gear, &ranked));
                items.push(companion);
                items.extend(weapon);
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
                   "Configs": [{}, {"Name": "Tank", "Upgrades": ["u1", "", "/Lotus/Upgrades/Mods/Warframe/Raw", "gone"],
                                    "AbilityOverride": {"Ability": "/Lotus/Powersuits/PowersuitAbilities/HelminthStunAbility", "Index": 2}}],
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
    fn drain_follows_slot_polarity() {
        // Primed Continuity (4, Madurai) at rank 10 in a Madurai slot; Overextended unpolarized.
        assert_eq!(mod_drain(4, 10, Some("AP_ATTACK"), Some("AP_ATTACK")), (7, PolarityFit::Match));
        assert_eq!(mod_drain(6, 5, Some("AP_DEFENSE"), None), (11, PolarityFit::Neutral));
        assert_eq!(mod_drain(6, 5, Some("AP_DEFENSE"), Some("AP_ATTACK")), (14, PolarityFit::Mismatch));
        // Summoner's Wrath (aura, -2) at rank 5 in a matching aura slot gives 14.
        assert_eq!(mod_drain(-2, 5, Some("AP_ATTACK"), Some("AP_ATTACK")), (-14, PolarityFit::Match));
        // Omni matches any mod; a removed polarity (universal) is neutral.
        assert_eq!(mod_drain(4, 10, Some("AP_ATTACK"), Some("AP_ANY")), (7, PolarityFit::Match));
        assert_eq!(mod_drain(-2, 5, Some("AP_TACTIC"), Some("AP_ANY")), (-14, PolarityFit::Match));
        assert_eq!(mod_drain(4, 10, Some("AP_ATTACK"), Some("AP_UNIVERSAL")), (14, PolarityFit::Neutral));
    }

    #[test]
    fn every_exalted_slot_is_read() {
        let root = serde_json::json!({
            "Suits": [{"ItemType": "/Lotus/Powersuits/Khora/KhoraPrime", "ItemId": {"$oid": "f"}}],
            "SpecialItems": [
                {"ItemType": "/Lotus/Powersuits/Khora/Kavat/KhoraPrimeKavatPowerSuit", "ItemId": {"$oid": "a"}},
                {"ItemType": "/Lotus/Types/Friendly/Pets/CatbrowPetWeapons/VenariPrimePetWeapon", "ItemId": {"$oid": "b"}},
                {"ItemType": "/Lotus/Powersuits/Khora/WhipClaw/KhoraWhipclawWeaponPrime", "ItemId": {"$oid": "c"}}
            ],
            "LoadOutPresets": { "NORMAL": [{ "s": {"ItemId": {"$oid": "f"}}, "a": {"ItemId": {"$oid": "a"}},
                "b": {"ItemId": {"$oid": "b"}}, "c": {"ItemId": {"$oid": "c"}} }] }
        });
        let slots: Vec<_> = parse(&root)[0].items.iter().map(|i| i.slot).collect();
        assert_eq!(slots, [LoadoutSlot::Warframe, LoadoutSlot::Companion, LoadoutSlot::CompanionWeapon, LoadoutSlot::Exalted]);
    }

    #[test]
    fn a_sentinel_uses_its_robotic_weapon_not_stale_claws() {
        let root = serde_json::json!({
            "Sentinels": [{"ItemType": "/Lotus/Types/Sentinels/SentinelPowersuits/PrismaShadePowerSuit", "ItemId": {"$oid": "s"}}],
            "SentinelWeapons": [{"ItemType": "/Lotus/Types/Sentinels/SentinelWeapons/Gremlin", "ItemId": {"$oid": "l"}}],
            "SpecialItems": [{"ItemType": "/Lotus/Types/Friendly/Pets/BeastWeapons/PanzerVulpaphylaPetWeapon", "ItemId": {"$oid": "b"}}],
            "LoadOutPresets": { "NORMAL": [{}], "SENTINEL": [{ "s": {"ItemId": {"$oid": "s"}}, "l": {"ItemId": {"$oid": "l"}}, "b": {"ItemId": {"$oid": "b"}} }] }
        });
        let items: Vec<_> = parse(&root)[0].items.iter().map(|i| (i.slot, i.unique_name.rsplit('/').next().unwrap().to_string())).collect();
        assert_eq!(items, [(LoadoutSlot::Companion, "PrismaShadePowerSuit".into()), (LoadoutSlot::RoboticWeapon, "Gremlin".into())]);
    }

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
        assert_eq!(frame.subsume, Some(Subsume { ability: "/Lotus/Powersuits/PowersuitAbilities/HelminthStunAbility".into(), replaces: 2 }));
        assert_eq!(p.items[1].subsume, None);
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
