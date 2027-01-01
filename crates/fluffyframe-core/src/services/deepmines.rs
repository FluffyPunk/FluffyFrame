//! Nightcap's Deepmines bounties, which the world state leaves out. Three are
//! permanent; the fourth is a Steel Path copy of one of them that changes with each
//! 2½-hour bounty rotation.

use chrono::{DateTime, Utc};

/// The syndicate the bounties belong to, and their drop tables' source.
pub const TAG: &str = "NightcapJournalSyndicate";

/// Enemy levels of the permanent bounties and of the Steel Path one.
pub const LEVELS: (u32, u32) = (30, 40);
pub const STEEL_PATH_LEVELS: (u32, u32) = (130, 140);

/// Mushrooms of the Entrance Caves, where every bounty's first stage is.
pub const CAVE_MUSHROOMS: [&str; 4] = ["Muck Bonnet", "Reeking Puffball", "Dull Button", "Violet's Bane"];

#[derive(Debug, PartialEq)]
pub struct DeepminesBounty {
    pub name: &'static str,
    /// The mushrooms of the area its other four stages are in.
    pub mushrooms: [&'static str; 4],
}

/// In unlock order; the Steel Path bounty cycles through them backwards.
pub const BOUNTIES: [DeepminesBounty; 3] = [
    DeepminesBounty { name: "Critter Liberation", mushrooms: ["Thunder-Button", "Devil's Cap", "Ferrofungus", "Vomval Trumpet"] },
    DeepminesBounty { name: "Corporate Restructuring", mushrooms: ["Winter Spear", "Ironwood", "Spring Popper", "Borica"] },
    DeepminesBounty { name: "Weed The Garden", mushrooms: ["Blister Stalk", "Thorn Tooth", "Gamma Berry", "Nonono"] },
];

const ROTATION_SECS: i64 = 9000;
/// A rotation seen in game: when it ended, and its Steel Path bounty. The game
/// files don't say how the bounty is chosen. Two rotations in a row (Weed The Garden,
/// then Corporate Restructuring) fit stepping back one bounty each rotation; the
/// rotation seed doesn't explain them any better than chance.
const SEEN: (i64, usize) = (1_798_831_779, 2);

/// The Steel Path bounty of the rotation ending at `expiry`. Rotations end about a
/// second earlier each time, hence rounding to the nearest one.
pub fn steel_path(expiry: DateTime<Utc>) -> &'static DeepminesBounty {
    let rotations = (expiry.timestamp() - SEEN.0 + ROTATION_SECS / 2).div_euclid(ROTATION_SECS);
    &BOUNTIES[(SEEN.1 as i64 - rotations).rem_euclid(BOUNTIES.len() as i64) as usize]
}

/// The bounty a drop table is for, by the table's name in the drop data
/// ("Nokko: Weed The Gardens Rewards (Steel Path)"), and whether it is the Steel Path one.
pub fn rewards_for(objective: &str) -> Option<(&'static DeepminesBounty, bool)> {
    let name = objective.strip_prefix("Nokko: ")?;
    let bounty = BOUNTIES.iter().find(|b| name.starts_with(b.name))?;
    Some((bounty, name.contains("(Steel Path)")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(secs, 0).unwrap()
    }

    #[test]
    fn steel_path_steps_back_each_rotation() {
        let name = |secs| steel_path(at(secs)).name;
        assert_eq!(name(SEEN.0), "Weed The Garden");
        // Rotations drift by a second; a few either way is still the same one.
        assert_eq!(name(SEEN.0 - 40), "Weed The Garden");
        assert_eq!(name(SEEN.0 + ROTATION_SECS - 1), "Corporate Restructuring");
        assert_eq!(name(SEEN.0 + 2 * ROTATION_SECS), "Critter Liberation");
        // The second sighting, the rotation ending 21:59:38 UTC on 2027-01-01.
        assert_eq!(name(1_798_840_778), "Corporate Restructuring");
        assert_eq!(name(SEEN.0 - ROTATION_SECS), "Critter Liberation");
    }

    #[test]
    fn drop_tables_name_their_bounty() {
        assert_eq!(rewards_for("Nokko: Weed The Gardens Rewards").map(|(b, sp)| (b.name, sp)), Some(("Weed The Garden", false)));
        assert_eq!(rewards_for("Nokko: Corporate Restructuring (Steel Path)").map(|(b, sp)| (b.name, sp)), Some(("Corporate Restructuring", true)));
        assert!(rewards_for("Nokko: Something Else").is_none());
        assert!(rewards_for("Critter Liberation Rewards").is_none());
    }
}
