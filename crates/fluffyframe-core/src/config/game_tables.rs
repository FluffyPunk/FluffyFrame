//! Static game naming tables (original: `config/shared/missionTypes.ts`,
//! `rivenStatDisplayNames.ts`, `relayNames.ts`, parts of `worldStateParser.ts`).

/// MT_* enum → label, matching DE's own dictionary.
pub fn mission_type_label(mt: &str) -> String {
    let label = match mt {
        "MT_ALCHEMY" => "Alchemy",
        "MT_ARENA" => "Arena",
        "MT_ARMAGEDDON" => "Void Armageddon",
        "MT_ARTIFACT" => "Disruption",
        "MT_ASSASSINATION" => "Assassination",
        "MT_ASSAULT" => "Assault",
        "MT_CAPTURE" => "Capture",
        "MT_CONVOY_DEFENSE" => "Convoy",
        "MT_CORRUPTION" => "Void Flood",
        "MT_COUNTER_INTEL" => "Deception",
        "MT_DEFENSE" => "Defense",
        "MT_DESCENT" => "Descendia",
        "MT_ENDLESS_CAPTURE" => "Legacyte Harvest",
        "MT_ENDLESS_DUVIRI" => "The Circuit",
        "MT_ENDLESS_EXTERMINATION" => "Sanctuary Onslaught",
        "MT_EVACUATION" => "Defection",
        "MT_EXCAVATE" => "Excavation",
        "MT_EXTERMINATION" => "Exterminate",
        "MT_HIVE" => "Hive",
        "MT_INTEL" => "Spy",
        "MT_JUNCTION" => "Solar Rail Junction",
        "MT_LANDSCAPE" => "Free Roam",
        "MT_MOBILE_DEFENSE" => "Mobile Defense",
        "MT_OFFERING" => "Shrine Defense",
        "MT_PAINT_FLOOD" => "Follie's Hunt",
        "MT_PURIFY" => "Infested Salvage",
        "MT_PURSUIT" => "Pursuit",
        "MT_PVP" => "Conclave",
        "MT_PVPVE" => "Faceoff",
        "MT_RACE" => "Rush",
        "MT_RAILJACK" => "Railjack",
        "MT_RESCUE" => "Rescue",
        "MT_RETRIEVAL" => "Hijack",
        "MT_SABOTAGE" => "Sabotage",
        "MT_SURVIVAL" => "Survival",
        "MT_TAU_WAR" => "The Perita Rebellion",
        "MT_TERRITORY" => "Interception",
        "MT_VAULTS" => "Netracell",
        "MT_VOID_CASCADE" => "Void Cascade",
        other => return title_case(other.trim_start_matches("MT_").replace('_', " ").as_str()),
    };
    label.to_string()
}

/// ExportRegions `missionIndex` → MT_* enum. Verified against live world state;
/// unknown indices return `None` instead of a guess.
pub fn mission_index_to_mt(index: i64) -> Option<&'static str> {
    Some(match index {
        0 => "MT_ASSASSINATION",
        1 => "MT_EXTERMINATION",
        2 => "MT_SURVIVAL",
        3 => "MT_RESCUE",
        4 => "MT_SABOTAGE",
        5 => "MT_CAPTURE",
        7 => "MT_INTEL",
        8 => "MT_DEFENSE",
        9 => "MT_MOBILE_DEFENSE",
        13 => "MT_TERRITORY",
        14 => "MT_RETRIEVAL",
        15 => "MT_HIVE",
        17 => "MT_EXCAVATE",
        21 => "MT_PURIFY",
        22 => "MT_ARENA",
        24 => "MT_PURSUIT",
        25 => "MT_RACE",
        26 => "MT_ASSAULT",
        27 => "MT_EVACUATION",
        28 => "MT_LANDSCAPE",
        31 => "MT_ENDLESS_DUVIRI",
        33 => "MT_ARTIFACT",
        34 => "MT_CORRUPTION",
        35 => "MT_VOID_CASCADE",
        36 => "MT_ARMAGEDDON",
        38 => "MT_ALCHEMY",
        40 => "MT_ENDLESS_CAPTURE",
        41 => "MT_OFFERING",
        42 => "MT_PVPVE",
        43 => "MT_DESCENT",
        44 => "MT_TAU_WAR",
        45 => "MT_PAINT_FLOOD",
        48 => "MT_CONVOY_DEFENSE",
        _ => return None,
    })
}

/// ExportRegions `missionIndex` → mission type label. Racket and Mayhem (Fornax,
/// Update 45) have no MT_* enum seen anywhere yet, so they're named by index.
pub fn mission_index_label(index: i64) -> Option<String> {
    match index {
        47 => Some("Racket".into()),
        49 => Some("Mayhem".into()),
        _ => mission_index_to_mt(index).map(mission_type_label),
    }
}

/// Enemy levels on every Fornax node, before what a bounty adds.
pub const FORNAX_LEVELS: (u32, u32) = (70, 75);

/// The mission on a Fornax node. DE's export has only half of them.
pub fn fornax_mission(node: &str) -> Option<&'static str> {
    Some(match node {
        "TauNode102" | "TauNode103" => "Assassination",
        "TauNode104" | "TauNode105" => "Void Cascade",
        "TauNode112" | "TauNode113" => "Mayhem",
        "TauNode120" | "TauNode121" => "Racket",
        "TauNode122" | "TauNode123" => "Spy",
        "TauNode124" | "TauNode125" => "Survival",
        _ => return None,
    })
}

/// (name, task) of a Fornax bounty challenge, by its name without the difficulty and
/// the difficulty (0 to 3); the community export has none of them yet. The targets are
/// the game files', with times rounded up to minutes as the game shows them. A target
/// of 0 is one that isn't known for sure, so the task goes without the number.
pub fn fornax_challenge(kind: &str, difficulty: usize) -> Option<(&'static str, String)> {
    let (name, task, targets) = match kind {
        "TauAssassinationFastComplete" => ("Expedited Elimination", "Defeat the Twins in |COUNT| minutes", [8, 7, 7, 6]),
        "TauCascadeBelowHalf" => ("Call the Cleaner", "Purge |COUNT| Exolizers with Threat below Severe", [2, 5, 6, 8]),
        "TauCascadeCompleteWaves" => ("Double Shift", "Complete |COUNT| waves", [3, 5, 0, 0]),
        "TauCascadeProtectPillars" => ("Aging Infrastructure", "Lose no more than |COUNT| Exolizers", [5, 4, 4, 2]),
        "TauCasinoUseSlotMachine" => ("Business & Pleasure", "Spin |COUNT| Three Eyed Jesters", [1, 1, 2, 3]),
        "TauDestroyDecoration" => ("Intimidation Tactics", "Destroy |COUNT| Decorations", [10, 20, 20, 40]),
        "TauFastComplete" => ("Rush Order", "Complete the mission in |COUNT| minutes", [8, 7, 6, 6]),
        // Off the boards since 45.0.5, for now.
        "TauKillBlackRainEnemies" => ("Drown the Drowners", "Kill |COUNT| Hive-drowned enemies or vulchies", [10, 20, 30, 40]),
        "TauKillEximus" => ("One For One", "Kill |COUNT| Eximus", [5, 10, 15, 20]),
        "TauKillWithSlotMachineWeapon" => ("Winning Spree", "Kill |COUNT| Drowners with Jackpot weapons", [3, 6, 9, 12]),
        "TauMayhemHighValueDestructibles" => ("Insurance Nightmare", "Destroy |COUNT| high-value objects", [15, 15, 15, 15]),
        // The files and the wiki disagree on the easiest, and the files make the hardest easier than it.
        "TauRacketKillThieves" => ("Easy Come, Easy Go", "Kill |COUNT| Drowner thieves", [0, 0, 12, 0]),
        "TauRacketLoseChipsOnDamage" => ("Slippery Chips", "Drop chips when taking damage", [0; 4]),
        "TauSpyAvoidHackingWrongVault" => ("Zero Margin", "Vault failure on passcode errors, one vault failure permitted", [0; 4]),
        "TauSurvivalAboveHalf" => ("Air Time", "Maintain life support for |COUNT| minutes", [2, 5, 4, 5]),
        _ => return None,
    };
    let task = match targets.get(difficulty) {
        Some(n) if *n > 0 => task.replace("|COUNT|", &n.to_string()),
        _ => task.replace("|COUNT| ", ""),
    };
    Some((name, task))
}

/// ExportRegions `factionIndex` → faction, as `faction_label` names the same
/// faction. 10 and 11 are the Tau factions, whose FC_* enums aren't known yet.
pub fn faction_index_label(index: i64) -> &'static str {
    match index {
        0 => "Grineer",
        1 => "Corpus",
        2 => "Infested",
        3 => "Corrupted",
        5 => "Sentient",
        7 => "Murmur",
        8 => "Scaldra",
        9 => "Techrot",
        10 => "Sump Dazannah",
        11 => "Fornax Drowners",
        12 => "Duviri",
        13 => "Tenno",
        _ => "",
    }
}

pub fn faction_label(fc: &str) -> String {
    match fc {
        "FC_GRINEER" => "Grineer".into(),
        "FC_CORPUS" => "Corpus".into(),
        "FC_INFESTATION" => "Infested".into(),
        "FC_OROKIN" => "Corrupted".into(),
        "FC_SENTIENT" => "Sentient".into(),
        "FC_NARMER" => "Narmer".into(),
        "FC_MITW" => "Murmur".into(),
        other => title_case(&other.trim_start_matches("FC_").replace('_', " ")),
    }
}

/// Void fissure tier from the world-state `Modifier`.
pub fn void_tier(modifier: &str) -> Option<&'static str> {
    Some(match modifier.trim_end_matches("Hard") {
        "VoidT1" => "Lith",
        "VoidT2" => "Meso",
        "VoidT3" => "Neo",
        "VoidT4" => "Axi",
        "VoidT5" => "Requiem",
        "VoidT6" => "Omnia",
        _ => return None,
    })
}

/// Sort order for fissure tiers.
pub fn void_tier_order(tier: &str) -> u8 {
    match tier {
        "Lith" => 1,
        "Meso" => 2,
        "Neo" => 3,
        "Axi" => 4,
        "Requiem" => 5,
        "Omnia" => 6,
        _ => 9,
    }
}

/// Relay hub nodes Baro and Varzia visit.
pub fn hub_label(node: &str) -> String {
    match node {
        "EarthHUB" => "Strata Relay (Earth)".into(),
        "MercuryHUB" => "Larunda Relay (Mercury)".into(),
        "SaturnHUB" => "Kronia Relay (Saturn)".into(),
        "PlutoHUB" => "Orcus Relay (Pluto)".into(),
        "ErisHUB" => "Kuiper Relay (Eris)".into(),
        "EuropaHUB" => "Leonov Relay (Europa)".into(),
        "VenusHUB" => "Vesper Relay (Venus)".into(),
        "TennoConHUB2" | "TennoConHUB" => "TennoCon Relay".into(),
        other => other.into(),
    }
}

/// Railjack nodes (`CrewBattleNode…`): name and Proxima. DE's region export
/// leaves them out; these come from the community export.
pub fn railjack_node(tag: &str) -> Option<(&'static str, &'static str)> {
    Some(match tag {
        "CrewBattleNode501" => ("Mordo Cluster", "Saturn Proxima"),
        "CrewBattleNode502" => ("Sover Strait", "Earth Proxima"),
        "CrewBattleNode503" => ("Bifrost Echo", "Venus Proxima"),
        "CrewBattleNode504" => ("Arva Vector", "Neptune Proxima"),
        "CrewBattleNode509" => ("Iota Temple", "Earth Proxima"),
        "CrewBattleNode511" => ("Beacon Shield Ring", "Venus Proxima"),
        "CrewBattleNode512" => ("Orvin-Haarc", "Venus Proxima"),
        "CrewBattleNode513" => ("Vesper Strait", "Venus Proxima"),
        "CrewBattleNode514" => ("Falling Glory", "Venus Proxima"),
        "CrewBattleNode515" => ("Luckless Expanse", "Venus Proxima"),
        "CrewBattleNode516" => ("Nu-gua Mines", "Neptune Proxima"),
        "CrewBattleNode518" => ("Ogal Cluster", "Earth Proxima"),
        "CrewBattleNode519" => ("Korm's Belt", "Earth Proxima"),
        "CrewBattleNode521" => ("Enkidu Ice Drifts", "Neptune Proxima"),
        "CrewBattleNode522" => ("Bendar Cluster", "Earth Proxima"),
        "CrewBattleNode523" => ("Mammon's Prospect", "Neptune Proxima"),
        "CrewBattleNode524" => ("Sovereign Grasp", "Neptune Proxima"),
        "CrewBattleNode525" => ("Brom Cluster", "Neptune Proxima"),
        "CrewBattleNode526" => ("Khufu Envoy", "Pluto Proxima"),
        "CrewBattleNode527" => ("Seven Sirens", "Pluto Proxima"),
        "CrewBattleNode528" => ("Obol Crossing", "Pluto Proxima"),
        "CrewBattleNode529" => ("Profit Margin", "Pluto Proxima"),
        "CrewBattleNode530" => ("Kasio's Rest", "Saturn Proxima"),
        "CrewBattleNode531" => ("Fenton's Field", "Pluto Proxima"),
        "CrewBattleNode533" => ("Nodo Gap", "Saturn Proxima"),
        "CrewBattleNode534" => ("Lupal Pass", "Saturn Proxima"),
        "CrewBattleNode535" => ("Vand Cluster", "Saturn Proxima"),
        "CrewBattleNode536" => ("Peregrine Axis", "Pluto Proxima"),
        "CrewBattleNode538" => ("Calabash", "Veil Proxima"),
        "CrewBattleNode539" => ("Numina", "Veil Proxima"),
        "CrewBattleNode540" => ("Arc Silver", "Veil Proxima"),
        "CrewBattleNode541" => ("Erato", "Veil Proxima"),
        "CrewBattleNode542" => ("Lu-yan", "Veil Proxima"),
        "CrewBattleNode543" => ("Sabmir Cloud", "Veil Proxima"),
        "CrewBattleNode550" => ("Nsu Grid", "Veil Proxima"),
        "CrewBattleNode553" => ("Flexa", "Veil Proxima"),
        "CrewBattleNode554" => ("H-2 Cloud", "Veil Proxima"),
        "CrewBattleNode555" => ("R-9 Cloud", "Veil Proxima"),
        "CrewBattleNode556" => ("Free Flight", "Earth Proxima"),
        "CrewBattleNode557" => ("Kuva Lich Confrontation", "Saturn Proxima"),
        "CrewBattleNode558" => ("Sister of Parvos Confrontation", "Neptune Proxima"),
        "CrewBattleNode559" => ("Technocyte Coda Concert", "Earth Proxima"),
        "CrewBattleNode560" => ("The Kuva Wytch", "Uranus Proxima"),
        "CrewBattleNode561" => ("Scoria's Angel", "Uranus Proxima"),
        _ => return None,
    })
}

pub fn syndicate_label(tag: &str) -> String {
    let label = match tag {
        "ArbitersSyndicate" => "Arbiters of Hexis",
        "CephalonSudaSyndicate" => "Cephalon Suda",
        "NewLokaSyndicate" => "New Loka",
        "PerrinSyndicate" => "The Perrin Sequence",
        "RedVeilSyndicate" => "Red Veil",
        "SteelMeridianSyndicate" => "Steel Meridian",
        "CetusSyndicate" => "Ostrons",
        "SolarisSyndicate" => "Solaris United",
        "EntratiSyndicate" => "Entrati",
        "NecraloidSyndicate" => "Necraloid",
        "QuillsSyndicate" => "The Quills",
        "VentKidsSyndicate" => "Ventkids",
        "VoxSyndicate" => "Vox Solaris",
        "ZarimanSyndicate" => "The Holdfasts",
        "KahlSyndicate" => "Kahl's Garrison",
        "EntratiLabSyndicate" => "Cavia",
        "HexSyndicate" => "The Hex",
        "TauFornaxSyndicate" => "Fornax Alliance",
        "HighMoonSyndicate" => "Cleaving Glaive",
        "ConclaveSyndicate" => "Conclave",
        "CephalonSimarisSyndicate" | "LibrarySyndicate" => "Cephalon Simaris",
        "RadioLegionSyndicate" => "Nightwave",
        other if other.starts_with("RadioLegion") => "Nightwave",
        other => return title_case(&split_camel(other.trim_end_matches("Syndicate"))),
    };
    label.to_string()
}

/// The syndicate whose own daily standing cap is the inventory field
/// `DailyAffiliation<suffix>`. (The bare `DailyAffiliation` is the cap the six
/// aligned syndicates share.)
pub fn daily_cap_syndicate(suffix: &str) -> Option<&'static str> {
    Some(match suffix {
        "Pvp" => "ConclaveSyndicate",
        "Library" => "LibrarySyndicate",
        "Cetus" => "CetusSyndicate",
        "Quills" => "QuillsSyndicate",
        "Solaris" => "SolarisSyndicate",
        "Ventkids" => "VentKidsSyndicate",
        "Vox" => "VoxSyndicate",
        "Entrati" => "EntratiSyndicate",
        "Necraloid" => "NecraloidSyndicate",
        "Kahl" => "KahlSyndicate",
        "Zariman" => "ZarimanSyndicate",
        "Cavia" => "EntratiLabSyndicate",
        "Hex" => "HexSyndicate",
        "Taufornax" => "TauFornaxSyndicate",
        "Glaive" => "HighMoonSyndicate",
        _ => return None,
    })
}

/// The sigil (DE uniqueName) with a syndicate's base (rank 0) emblem, for the
/// syndicates DE's export has one for: the aligned six, Conclave and Simaris.
/// Open-world syndicates only have rank sigils there; their logos are bundled
/// with the app instead.
pub fn syndicate_emblem(tag: &str) -> Option<String> {
    let sigil = match tag {
        "ArbitersSyndicate" => "SyndicateSigilArbitersOfHexisA",
        "CephalonSudaSyndicate" => "SyndicateSigilCephalonSudaA",
        "NewLokaSyndicate" => "SyndicateSigilNewLokaA",
        "PerrinSyndicate" => "SyndicateSigilPerrinSequenceA",
        "RedVeilSyndicate" => "SyndicateSigilRedVeilA",
        "SteelMeridianSyndicate" => "SyndicateSigilSteelMeridianA",
        "ConclaveSyndicate" => "SyndicateSigilConclaveA",
        // "Cephalon Simaris Sigil" (the wiki's name), the Sanctuary Warden.
        "LibrarySyndicate" | "CephalonSimarisSyndicate" => "CollectorSigil",
        _ => return None,
    };
    Some(format!("/Lotus/Upgrades/Skins/Sigils/{sigil}"))
}

/// Every stat DE's riven tables can roll (ExportUpgrades, 2026-11), including
    /// the combined elements, newer factions and newer gun/melee stats.
pub const RIVEN_STAT_TAGS: [&str; 54] = [
    "ComboDurationMod", "SlideAttackCritChanceMod", "WeaponAmmoEfficiency", "WeaponAmmoMaxMod",
    "WeaponArmorPiercingDamageMod", "WeaponBlastDamageMod", "WeaponClipMaxMod", "WeaponCorrosiveDamageMod",
    "WeaponCritChanceMod", "WeaponCritDamageMod", "WeaponDamageAmountMod", "WeaponElectricityDamageMod",
    "WeaponFactionDamageCorpus", "WeaponFactionDamageGrineer", "WeaponFactionDamageInfested",
    "WeaponFactionDamageOrokin", "WeaponFactionDamageScaldra", "WeaponFactionDamageTechrot",
    "WeaponFireDamageMod", "WeaponFireIterationsMod", "WeaponFireRateMod", "WeaponFreezeDamageMod",
    "WeaponGasDamageMod", "WeaponImpactDamageMod", "WeaponMagazineReloadHolstered", "WeaponMagneticDamageMod",
    "WeaponMeleeComboBonusOnHitMod", "WeaponMeleeComboEfficiencyMod", "WeaponMeleeComboInitialBonusMod",
    "WeaponMeleeComboPointsOnHitMod", "WeaponMeleeDamageMod", "WeaponMeleeFactionDamageCorpus",
    "WeaponMeleeFactionDamageGrineer", "WeaponMeleeFactionDamageInfested", "WeaponMeleeFinisherDamageMod",
    "WeaponMeleeHeavyAttackChargeMod", "WeaponMeleeHeavyAttackDamageMod", "WeaponMeleeParryAngleMod",
    "WeaponMeleeRangeIncMod", "WeaponMeleeSlamDamageMod", "WeaponProcTimeMod", "WeaponProjectileSpeedMod",
    "WeaponPunctureDepthMod", "WeaponRadiationDamageMod", "WeaponRecoilReductionMod", "WeaponReloadSpeedMod",
    "WeaponSlashDamageMod", "WeaponStatusDamage", "WeaponStunChanceMod", "WeaponToxinDamageMod",
    "WeaponViralDamageMod", "WeaponWeakpointCriticalChance", "WeaponWeakpointDamage", "WeaponZoomFovMod",
];

/// Riven buff tag → display name.
pub fn riven_stat_label(tag: &str, melee: bool) -> String {
    // Gun-side tags stand for their melee counterparts in the good-rolls sheet.
    if melee {
        match tag {
            "WeaponFireRateMod" => return "Attack Speed".into(),
            "WeaponDamageAmountMod" => return "Melee Damage".into(),
            "WeaponAmmoEfficiency" => return "Heavy Attack Efficiency".into(),
            _ => {}
        }
    }
    let label = match tag {
        "WeaponCritChanceMod" => "Critical Chance",
        "WeaponCritDamageMod" => "Critical Damage",
        "WeaponFireIterationsMod" => "Multishot",
        "WeaponFireRateMod" => "Fire Rate",
        "WeaponDamageAmountMod" => "Damage",
        "WeaponMeleeDamageMod" => "Melee Damage",
        "WeaponReloadSpeedMod" => "Reload Speed",
        "WeaponStunChanceMod" => "Status Chance",
        "WeaponProcTimeMod" => "Status Duration",
        "WeaponPunctureDepthMod" => "Punch Through",
        "WeaponClipMaxMod" => "Magazine Capacity",
        "WeaponAmmoMaxMod" => "Ammo Maximum",
        "WeaponRecoilReductionMod" => "Weapon Recoil",
        "WeaponZoomFovMod" => "Zoom",
        "WeaponProjectileSpeedMod" => "Projectile Speed",
        "WeaponImpactDamageMod" => "Impact",
        "WeaponArmorPiercingDamageMod" => "Puncture",
        "WeaponSlashDamageMod" => "Slash",
        "WeaponFreezeDamageMod" => "Cold",
        "WeaponFireDamageMod" => "Heat",
        "WeaponElectricityDamageMod" => "Electricity",
        "WeaponToxinDamageMod" => "Toxin",
        "WeaponFactionDamageGrineer" => "Damage to Grineer",
        "WeaponFactionDamageCorpus" => "Damage to Corpus",
        "WeaponFactionDamageInfested" => "Damage to Infested",
        "WeaponMeleeRangeIncMod" => "Range",
        "ComboDurationMod" => "Combo Duration",
        "SlideAttackCritChanceMod" => "Slide Attack",
        "WeaponMeleeFinisherDamageMod" => "Finisher Damage",
        "WeaponMeleeComboEfficiencyMod" => "Heavy Attack Efficiency",
        "WeaponMeleeComboInitialBonusMod" => "Initial Combo",
        "WeaponMeleeComboPointsOnHitMod" => "Chance to Gain Combo Count",
        "WeaponMeleeComboBonusOnHitMod" => "Additional Combo Count Chance",
        "WeaponMeleeFactionDamageCorpus" => "Damage to Corpus",
        "WeaponMeleeFactionDamageGrineer" => "Damage to Grineer",
        "WeaponMeleeFactionDamageInfested" => "Damage to Infested",
        // Combined elements.
        "WeaponBlastDamageMod" => "Blast",
        "WeaponCorrosiveDamageMod" => "Corrosive",
        "WeaponGasDamageMod" => "Gas",
        "WeaponMagneticDamageMod" => "Magnetic",
        "WeaponRadiationDamageMod" => "Radiation",
        "WeaponViralDamageMod" => "Viral",
        // Newer factions.
        "WeaponFactionDamageOrokin" => "Damage to Orokin",
        "WeaponFactionDamageScaldra" => "Damage to Scaldra",
        "WeaponFactionDamageTechrot" => "Damage to Techrot",
        // Newer gun stats.
        "WeaponAmmoEfficiency" => "Ammo Efficiency",
        "WeaponStatusDamage" => "Status Damage",
        "WeaponWeakpointDamage" => "Weak Point Damage",
        "WeaponWeakpointCriticalChance" => "Weak Point Critical Chance",
        "WeaponMagazineReloadHolstered" => "Magazine Reloaded/s when Holstered",
        // Newer melee stats.
        "WeaponMeleeHeavyAttackChargeMod" => "Heavy Attack Wind Up Speed",
        "WeaponMeleeHeavyAttackDamageMod" => "Melee Damage on Heavy Attack",
        "WeaponMeleeSlamDamageMod" => "Slam Attack Damage",
        "WeaponMeleeParryAngleMod" => "Parry Angle",
        other => other,
    };
    label.to_string()
}

pub fn polarity_label(pol: &str) -> &'static str {
    match pol {
        "AP_ATTACK" => "Madurai",
        "AP_DEFENSE" => "Vazarin",
        "AP_TACTIC" => "Naramon",
        "AP_POWER" => "Zenurik",
        "AP_WARD" => "Unairu",
        "AP_PRECEPT" => "Penjaga",
        "AP_UMBRA" => "Umbra",
        "AP_UNIVERSAL" => "Universal",
        "AP_ANY" => "Aura",
        _ => "",
    }
}

/// "HELLO world" → "Hello World".
pub fn title_case(s: &str) -> String {
    s.split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars.flat_map(char::to_lowercase)).collect(),
                None => String::new(),
            }
        })
        .collect::<Vec<String>>()
        .join(" ")
}

/// "AshPrimeChassis" → "Ash Prime Chassis".
pub fn split_camel(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if i > 0 {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            let boundary = (c.is_uppercase() && (prev.is_lowercase() || (prev.is_uppercase() && next_lower)))
                || (c.is_ascii_digit() && prev.is_alphabetic())
                || (c.is_alphabetic() && prev.is_ascii_digit());
            if boundary {
                out.push(' ');
            }
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {

    #[test]
    fn daily_caps() {
        assert_eq!(daily_cap_syndicate("Library"), Some("LibrarySyndicate"));
        assert_eq!(daily_cap_syndicate("Cavia"), Some("EntratiLabSyndicate"));
        assert_eq!(daily_cap_syndicate("Taufornax"), Some("TauFornaxSyndicate"));
        assert_eq!(daily_cap_syndicate("Glaive"), Some("HighMoonSyndicate"));
        assert_eq!(daily_cap_syndicate(""), None);
    }

    #[test]
    fn syndicate_emblems() {
        assert_eq!(syndicate_emblem("RedVeilSyndicate").as_deref(), Some("/Lotus/Upgrades/Skins/Sigils/SyndicateSigilRedVeilA"));
        assert_eq!(syndicate_emblem("ConclaveSyndicate").as_deref(), Some("/Lotus/Upgrades/Skins/Sigils/SyndicateSigilConclaveA"));
        assert_eq!(syndicate_emblem("CetusSyndicate"), None);
        assert_eq!(syndicate_emblem("LibrarySyndicate").as_deref(), Some("/Lotus/Upgrades/Skins/Sigils/CollectorSigil"));
        assert_eq!(syndicate_emblem("EventSyndicate"), None);
    }

    use super::*;

    #[test]
    fn camel_split() {
        assert_eq!(split_camel("AshPrimeChassis"), "Ash Prime Chassis");
        assert_eq!(split_camel("Booster3Day"), "Booster 3 Day");
        assert_eq!(split_camel("RJWeapon"), "RJ Weapon");
    }

    #[test]
    fn labels() {
        assert_eq!(mission_type_label("MT_TERRITORY"), "Interception");
        assert_eq!(mission_type_label("MT_NEW_THING"), "New Thing");
        assert_eq!(mission_index_label(48).as_deref(), Some("Convoy"));
        assert_eq!(mission_index_label(49).as_deref(), Some("Mayhem"));
        assert_eq!(mission_index_label(46), None);
        assert_eq!(faction_index_label(11), "Fornax Drowners");
        assert_eq!(faction_label("FC_MITW"), "Murmur");
        assert_eq!(void_tier("VoidT4Hard"), Some("Axi"));
        assert_eq!(syndicate_label("ArbitersSyndicate"), "Arbiters of Hexis");
        assert_eq!(railjack_node("CrewBattleNode502"), Some(("Sover Strait", "Earth Proxima")));
        assert_eq!(railjack_node("SolNode1"), None);
    }
}
