//! Features an account unlocks as it progresses, and what each one needs. New in
//! this port: the original shows every feature to everyone.
//!
//! A new player has no use for Steel Path or Archon Hunt timers, and their names
//! alone spoil quests not played yet, so views cover what the inventory shows as
//! still locked. The requirements are the Warframe wiki's (wiki.warframe.com, read
//! December 2026; each arm of [`Feature::requirements`] names its page), checked
//! against what the inventory carries: completed quest keys, cleared nodes,
//! syndicate ranks and Mastery Rank. A condition the inventory can't show (a
//! Netracell played, the Helminth segment built, an Elite Archimedea cleared) is
//! left out, so a feature never stays covered for something the app can't see.
//! A feature the inventory shows in use (an owned riven, an installed Incarnon
//! Genesis) counts as unlocked whatever its requirements say.

use super::inventory::Inventory;

/// A quest, by its key in `QuestKeys` (DE's `ExportKeys` uniqueName).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quest {
    pub key: &'static str,
    /// English name; the UI shows it translated like other game text.
    pub name: &'static str,
}

const fn quest(key: &'static str, name: &'static str) -> Quest {
    Quest { key, name }
}

pub const VORS_PRIZE: Quest = quest("/Lotus/Types/Keys/VorsPrize/VorsPrizeQuestKeyChain", "Vor's Prize");
pub const THE_TEACHER: Quest = quest("/Lotus/Types/Keys/ModQuest/ModQuestKeyChain", "The Teacher");
pub const STOLEN_DREAMS: Quest = quest("/Lotus/Types/Keys/SpyQuestKeyChain/SpyQuestKeyChain", "Stolen Dreams");
pub const VOX_SOLARIS: Quest = quest("/Lotus/Types/Keys/SolarisQuest/SolarisQuestKeyChain", "Vox Solaris");
pub const THE_SECOND_DREAM: Quest = quest("/Lotus/Types/Keys/OrokinMoonQuest/OrokinMoonQuestKeyChain", "The Second Dream");
pub const THE_WAR_WITHIN: Quest = quest("/Lotus/Types/Keys/WarWithinQuest/WarWithinQuestKeyChain", "The War Within");
pub const CHAINS_OF_HARROW: Quest = quest("/Lotus/Types/Keys/PriestFrameQuest/PriestQuestKeyChain", "Chains of Harrow");
pub const HEART_OF_DEIMOS: Quest = quest("/Lotus/Types/Keys/InfestedMicroplanetQuest/InfestedMicroplanetQuestKeyChain", "Heart of Deimos");
pub const THE_NEW_WAR: Quest = quest("/Lotus/Types/Keys/NewWarQuest/NewWarQuestKeyChain", "The New War");
pub const ANGELS_OF_THE_ZARIMAN: Quest = quest("/Lotus/Types/Keys/ZarimanQuest/ZarimanQuestKeyChain", "Angels of the Zariman");
pub const VEILBREAKER: Quest = quest("/Lotus/Types/Keys/KahlQuest/KahlQuestKeyChain", "Veilbreaker");
pub const THE_DUVIRI_PARADOX: Quest = quest("/Lotus/Types/Keys/DuviriQuest/DuviriQuestKeyChain", "The Duviri Paradox");
pub const WHISPERS_IN_THE_WALLS: Quest = quest("/Lotus/Types/Keys/EntratiLab/EntratiQuestKeyChain", "Whispers in the Walls");
pub const THE_HEX: Quest = quest("/Lotus/Types/Keys/1999Quest/1999QuestKeyChain", "The Hex");
pub const THE_OLD_PEACE: Quest = quest("/Lotus/Types/Keys/TauPrequel/TauPrequelQuestKeyChain", "The Old Peace");
pub const TAU: Quest = quest("/Lotus/Types/Keys/TauFornaxQuest/TauFornaxQuestKeyChain", "Tau");

/// One condition of a feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requirement {
    Quest(Quest),
    MasteryRank(u32),
    /// A syndicate rank (the inventory's `Title`), by syndicate tag.
    SyndicateRank { tag: &'static str, rank: i64 },
    /// A junction cleared: its node tag, and the planet it leads to.
    Junction { tag: &'static str, planet: &'static str },
    /// The Origin System star chart up to The New War. The inventory has no flag
    /// for it, and DE's export doesn't say which nodes come before that quest, so
    /// a node cleared on the Steel Path stands in for it.
    StarChart,
}

impl Requirement {
    /// Whether the account meets it; `None` when the inventory can't tell.
    pub fn met(&self, inv: &Inventory) -> Option<bool> {
        Some(match *self {
            Requirement::Quest(q) => inv.completed_quests.as_ref()?.contains(q.key),
            Requirement::MasteryRank(rank) => inv.mastery_rank >= rank,
            Requirement::SyndicateRank { tag, rank } => inv.affiliations.iter().any(|a| a.tag == tag && a.title >= rank),
            Requirement::Junction { tag, .. } => inv.nodes.iter().any(|n| n.tag == tag && n.completes > 0),
            Requirement::StarChart => inv.nodes.iter().any(|n| n.steel_path),
        })
    }
}

/// A part of the game some view shows that an account has to unlock first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Feature {
    Rivens,
    SteelPath,
    Arbitrations,
    Sorties,
    ArchonHunt,
    Focus,
    Eidolons,
    ProfitTaker,
    Nightwave,
    Helminth,
    Incarnon,
    /// Duviri: the Circuit and Acrithis.
    Duviri,
    CircuitSteelPath,
    DeepArchimedea,
    TemporalArchimedea,
    TheIcebind,
    Descendia,
    MaroosAyatanHunt,
    CephalonMelica,
    Nightcap,
    Palladino,
    Natahgasa,
    /// Open worlds and hubs, for their bounties and vendors.
    PlainsOfEidolon,
    OrbVallis,
    CambionDrift,
    Zariman,
    /// Albrecht's Laboratories and the Sanctum Anatomica: Netracells, Cavia.
    Laboratories,
    /// Höllvania and the 1999 calendar.
    Hollvania,
    Fornax,
}

impl Feature {
    /// What the wiki says it takes, minus what the inventory can't show.
    pub fn requirements(self) -> &'static [Requirement] {
        use Requirement::{Junction, MasteryRank, Quest as Q, StarChart, SyndicateRank};
        match self {
            // Riven_Mods: "A single Riven mod is given to players upon completion of The War Within quest."
            Feature::Rivens => &[Q(THE_WAR_WITHIN)],
            // The_Steel_Path: "players must have completed all nodes accessible prior to The New War".
            // Its incursions and Teshin's Steel Path Honors come with it.
            Feature::SteelPath => &[StarChart],
            // Arbitrations: "unlocked from gaining access to Pluto and completing the Eris Junction task".
            Feature::Arbitrations => &[Junction { tag: "PlutoToErisJunction", planet: "Eris" }],
            // Sortie: "requires Mastery Rank 5, completion of The War Within and completion of Oro, Earth"
            // (Oro comes before The War Within can be started).
            Feature::Sorties => &[MasteryRank(5), Q(THE_WAR_WITHIN)],
            // Archon_Hunt: "Access to Archon Hunts requires completion of Veilbreaker."
            Feature::ArchonHunt => &[Q(VEILBREAKER)],
            // Focus: "Players unlock their first Focus abilities after completing The Second Dream quest".
            Feature::Focus => &[Q(THE_SECOND_DREAM)],
            // Eidolon_Teralyst: "players that have not unlocked Transference from The War Within won't
            // have any means to properly fight".
            Feature::Eidolons => &[Q(THE_WAR_WITHIN)],
            // Profit-Taker_Orb: "requiring the rank of Old Mate within Solaris United".
            Feature::ProfitTaker => &[SyndicateRank { tag: "SolarisSyndicate", rank: 5 }],
            // Nightwave: "available after completion of The Teacher quest".
            Feature::Nightwave => &[Q(THE_TEACHER)],
            // Helminth: "requires Mastery Rank 8 and Rank 3 - Associate with the Entrati".
            Feature::Helminth => &[MasteryRank(8), SyndicateRank { tag: "EntratiSyndicate", rank: 3 }],
            // Incarnon: "Zariman Incarnon weapons are accessible by completing Angels of the Zariman."
            // Genesis adapters (The Duviri Paradox and the Steel Path) show up as installed ones.
            Feature::Incarnon => &[Q(ANGELS_OF_THE_ZARIMAN)],
            // The_Circuit: "It can be accessed after completing The Duviri Paradox quest."
            // Acrithis "appears throughout Duviri and in the Dormizone".
            Feature::Duviri => &[Q(THE_DUVIRI_PARADOX)],
            Feature::CircuitSteelPath => &[Q(THE_DUVIRI_PARADOX), StarChart],
            // Deep_Archimedea: "completion of the Whispers in the Walls quest, having completed one
            // Netracell mission and being Rank 5 - Illuminate with the Cavia".
            Feature::DeepArchimedea => &[Q(WHISPERS_IN_THE_WALLS), SyndicateRank { tag: "EntratiLabSyndicate", rank: 5 }],
            // Temporal_Archimedea: "completion of The Hex quest and being Rank 5 - Pizza Party with The Hex".
            Feature::TemporalArchimedea => &[Q(THE_HEX), SyndicateRank { tag: "HexSyndicate", rank: 5 }],
            // The_Icebind: "requires completion of Angels of the Zariman and Whispers in the Walls,
            // along with" an Elite Archimedea.
            Feature::TheIcebind => &[Q(ANGELS_OF_THE_ZARIMAN), Q(WHISPERS_IN_THE_WALLS)],
            // The_Descendia: "Access to this mission requires completion of The Old Peace quest."
            Feature::Descendia => &[Q(THE_OLD_PEACE)],
            // Maroo: she "will patiently wait for the Stolen Dreams quest to be completed before she
            // starts offering you weekly Ayatan Hunt missions".
            Feature::MaroosAyatanHunt => &[Q(STOLEN_DREAMS)],
            // Cephalon_Melica: "Unlocked after completing both Angels of the Zariman and Whispers in the Walls."
            Feature::CephalonMelica => &[Q(ANGELS_OF_THE_ZARIMAN), Q(WHISPERS_IN_THE_WALLS)],
            // Nightcap: "Please complete The New War quest before proceeding."
            Feature::Nightcap => &[Q(THE_NEW_WAR)],
            // Palladino: "Riven Slivers can be traded to Palladino in Iron Wake on Earth after completion
            // of Chains of Harrow."
            Feature::Palladino => &[Q(CHAINS_OF_HARROW)],
            // Natahgasa: "Complete Tau (Quest) and reach Rank 5 at the Fornax Alliance before continuing."
            Feature::Natahgasa => &[Q(TAU), SyndicateRank { tag: "TauFornaxSyndicate", rank: 5 }],
            // Plains_of_Eidolon: "unlocked directly after completing Vor's Prize".
            Feature::PlainsOfEidolon => &[Q(VORS_PRIZE)],
            // Orb_Vallis: "Players must complete the Vox Solaris quest in order to gain access to these bounties."
            Feature::OrbVallis => &[Q(VOX_SOLARIS)],
            // Cambion_Drift: "available after initiating the Heart of Deimos quest"; only completed
            // quests are kept, so this waits for the quest's end.
            Feature::CambionDrift => &[Q(HEART_OF_DEIMOS)],
            // Chrysalith: "Must have Angels of the Zariman completed to access."
            Feature::Zariman => &[Q(ANGELS_OF_THE_ZARIMAN)],
            // Albrecht's_Laboratories: "available upon completion of Whispers in the Walls"; Netracells:
            // "requires completion of the Whispers in the Walls quest".
            Feature::Laboratories => &[Q(WHISPERS_IN_THE_WALLS)],
            // Höllvania and 1999_Calendar: "unlocked after completing The Hex quest".
            Feature::Hollvania => &[Q(THE_HEX)],
            // Fornax: "Access to Fornax requires completion of the Tau quest."
            Feature::Fornax => &[Q(TAU)],
        }
    }

    /// The inventory shows the feature in use.
    fn in_use(self, inv: &Inventory) -> bool {
        match self {
            Feature::Rivens => !inv.rivens.is_empty(),
            Feature::Incarnon => inv.equipment.iter().any(|e| e.incarnon),
            Feature::Helminth => inv.invigoration_week.is_some() || !inv.subsumed_suits.is_empty(),
            _ => false,
        }
    }

    /// The requirements the account still misses; `None` when the feature is
    /// unlocked or the inventory can't tell.
    pub fn missing(self, inv: &Inventory) -> Option<Vec<Requirement>> {
        if self.in_use(inv) {
            return None;
        }
        let mut missing = Vec::new();
        for r in self.requirements() {
            if !r.met(inv)? {
                missing.push(*r);
            }
        }
        (!missing.is_empty()).then_some(missing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inventory(json: &str) -> Inventory {
        Inventory::parse_text(json).unwrap()
    }

    #[test]
    fn a_new_account_misses_quests_and_ranks() {
        let inv = inventory(&format!(
            r#"{{"Suits": [], "PlayerLevel": 3,
                "QuestKeys": [{{"ItemType": "{}", "Completed": true}}, {{"ItemType": "{}", "Completed": false}}],
                "Missions": [{{"Tag": "SolNode1", "Completes": 1}}]}}"#,
            VORS_PRIZE.key, THE_WAR_WITHIN.key
        ));
        assert_eq!(Feature::PlainsOfEidolon.missing(&inv), None);
        // Started, not completed.
        assert_eq!(Feature::Rivens.missing(&inv), Some(vec![Requirement::Quest(THE_WAR_WITHIN)]));
        assert_eq!(Feature::Sorties.missing(&inv), Some(vec![Requirement::MasteryRank(5), Requirement::Quest(THE_WAR_WITHIN)]));
        assert_eq!(Feature::SteelPath.missing(&inv), Some(vec![Requirement::StarChart]));
        assert!(Feature::Arbitrations.missing(&inv).is_some());
        assert!(Feature::ProfitTaker.missing(&inv).is_some());
    }

    #[test]
    fn progress_and_use_unlock() {
        let inv = inventory(&format!(
            r#"{{"Suits": [], "PlayerLevel": 9,
                "QuestKeys": [{{"ItemType": "{}", "Completed": true}}],
                "Missions": [{{"Tag": "PlutoToErisJunction", "Completes": 1}}, {{"Tag": "SolNode1", "Completes": 2, "Tier": 1}}],
                "Affiliations": [{{"Tag": "SolarisSyndicate", "Standing": 0, "Title": 5}}, {{"Tag": "EntratiSyndicate", "Standing": 0, "Title": 2}}],
                "InfestedFoundry": {{"ConsumedSuits": [{{"s": "/Lotus/Powersuits/Excalibur/Excalibur"}}]}}}}"#,
            THE_DUVIRI_PARADOX.key
        ));
        for f in [Feature::Arbitrations, Feature::SteelPath, Feature::ProfitTaker, Feature::Duviri, Feature::CircuitSteelPath] {
            assert_eq!(f.missing(&inv), None, "{f:?}");
        }
        // Entrati rank 2 is short of the Helminth's 3, but a subsumed Warframe shows it built.
        assert_eq!(Feature::Helminth.missing(&inv), None);
    }

    #[test]
    fn no_quest_list_means_unknown() {
        let inv = inventory(r#"{"Suits": [], "PlayerLevel": 1}"#);
        assert_eq!(Feature::Rivens.missing(&inv), None);
        // MR 1 is short of Sorties' 5, but their quest can't be judged either; the Steel Path can.
        assert_eq!(Feature::Sorties.missing(&inv), None);
        assert!(Feature::SteelPath.missing(&inv).is_some());
    }
}
