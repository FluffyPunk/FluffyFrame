//! Names and descriptions of Descendia floor challenges, by DE's tag (no original:
//! WFHelper predates the Descendia). Neither DE's export nor WFCD has this text,
//! so it is written here from the WARFRAME wiki's Descendia page; tags are matched
//! to the wiki's names through the auras and enemy specs DE's `DescentManifest`
//! gives each tag.

use crate::i18n::{tr, trf};

/// A challenge's name and, when known, its description. `NC_` tags are the
/// enemy-free variants of the environmental hazards; unknown tags read as words.
pub fn challenge(tag: &str) -> (String, Option<String>) {
    if let Some(base) = tag.strip_prefix("NC_") {
        let (name, desc) = challenge(base);
        let none = tr("No enemies.");
        return (name, Some(desc.map_or_else(|| none.to_string(), |d| format!("{d} {none}"))));
    }
    let half = |boss: &str| trf("Defeat a set number of enemies and {}, who appears once half of them are down.", &[&boss]);
    let archon = || tr("Defeat the Archon, then remove its Shard by interacting with it. The Shard is not yours to keep.").to_string();
    let (name, desc): (&str, String) = match tag {
        // Floors without a penance: the objective is the challenge.
        "CollectionBasic" => (tr("Gather"), tr("Collect a set number of Vitoplast (30 on Normal).").into()),
        "BasicRace" => (tr("Time Tribulation"), tr("Race through the gates in order before time runs out. Each gate adds 5 seconds.").into()),
        "RaceHorse" => (tr("Kaithe Race"), tr("Race through the gates in order aboard a Kaithe. Each gate adds 5 seconds.").into()),
        "HorseCombatOnly" => (
            tr("Battle Kaithes"),
            tr("Destroy a set number of hologlobes aboard a Kaithe. Dismounting, most abilities, primary and melee weapons are disabled; without a secondary you get a Lato.").into(),
        ),
        "BasicBreakTargets" => (tr("Destroy Hologlobes"), tr("Destroy a set number of floating hologlobes.").into()),
        "BasicLoot" => (tr("Plunder"), tr("30 seconds to loot the storage containers.").into()),
        "BasicMimics" => (tr("Plunder Roulette"), tr("30 seconds to loot the storage lockers. Some are Sentient Mimics.").into()),
        "BasicLootCreatures" => (tr("Gruzzling Plunder"), tr("Kill 6 Gruzzlings before they escape with their rewards. Eximus count.").into()),
        "TheSergeant" => (tr("The Sergeant"), tr("All enemies are snipers.").into()),
        // Protoframes: the checkpoints and the final floor.
        "Wisp" => (tr("Marie's Sanctuary"), tr("Checkpoint: choose one of Marie's blessings.").into()),
        "Harrow" => (tr("Lyon's Sanctuary"), tr("Checkpoint: choose one of Lyon's blessings.").into()),
        "Devil" => (tr("Roathe's Oblivion"), tr("The final boss fight against Roathe.").into()),
        // Bosses.
        "CorruptedVor" => (tr("Corrupted Vor"), half(tr("Corrupted Vor"))),
        "HyenaPack" => (tr("Hyena Pack"), half(tr("Hyena Pack"))),
        "Phorid" => (tr("Phorid"), half(tr("Phorid"))),
        "JohnProdman" => (tr("The Prodmen"), half(tr("John Prodman"))),
        "ArbitersNightmareLich" => (
            tr("Kuva Lich"),
            tr("Defeat a set number of enemies and a Kuva Lich, who appears with an Arbitration Drone once half of them are down.").into(),
        ),
        "ArbitersNightmareLawyer" => (
            tr("Sister of Parvos"),
            tr("Defeat a set number of enemies and a Sister of Parvos, who appears with her Hound and a respawning Arbitration Drone once half of them are down.").into(),
        ),
        "InfestedLichDuo" => (tr("Technocyte Coda Duet"), tr("Defeat a duet of Technocyte Coda and a set number of enemies.").into()),
        "InfestedBoyband" => (tr("Technocyte Coda"), tr("Defeat a full band of Technocyte Coda and a set number of enemies.").into()),
        "Raptor2" => (tr("Raptors"), tr("Defeat 3 Raptors and their Gravity Conveyors.").into()),
        "StalkerParty" => (tr("Stalkers"), tr("Defeat every Acolyte; they all spawn at once. No Steel Essence drops.").into()),
        "Octopede" => (
            tr("The Fragmented"),
            tr("Defeat one of The Fragmented's three variants. It may come with The Fragmented Tide or start at phase 2.").into(),
        ),
        "Oraxia" => (tr("Oraxia"), tr("Defeat Oraxia, here with two health bars.").into()),
        "Kullervo" => (tr("Untamed Guilt"), tr("Defeat Kullervo.").into()),
        "99TankP1" => (
            tr("H-09 Efervon Tank"),
            tr("Defeat the tank in its Scaldra form, with a single health bar. Its Thermian RPGs carry over to later Infernums.").into(),
        ),
        "99TankP2" => (tr("H-09 Efervon Tank (Techrot)"), tr("Defeat the tank in its Techrot-infested form.").into()),
        "ArchonAmar" => (tr("Archon Amar"), archon()),
        "ArchonBoreal" => (tr("Archon Boreal"), archon()),
        "ArchonNira" => (tr("Archon Nira"), archon()),
        // Eximus Cabals: Eximus spawn far more often, limited to three kinds.
        "FireAndIce" => (tr("Eximus Cabal: Fire & Ice"), tr("Eximus spawn far more often: Arctic, Arson and Blitz only.").into()),
        "JadeGuardian" => (tr("Eximus Cabal: Jade Guardian"), tr("Eximus spawn far more often: Guardian, Jade Light and Shock only.").into()),
        "ShockingLeech" => (tr("Eximus Cabal: Shocking Leech"), tr("Eximus spawn far more often: Leech, Shock and Venomous only.").into()),
        "ToxicFire" => (tr("Eximus Cabal: Toxic Flames"), tr("Eximus spawn far more often: Arson, Shock and Venomous only.").into()),
        "BlitzLeech" => (tr("Eximus Cabal: Leech Blitz"), tr("Eximus spawn far more often: Blitz, Guardian and Leech only.").into()),
        // These four by their aura's name alone (the wiki gives no tags).
        "VeryToxic" => (tr("Eximus Cabal: Toxic Leech"), tr("Eximus spawn far more often: Energy Leech, Leech and Venomous only.").into()),
        "PowerHouse" => (tr("Eximus Cabal: Power Hungry"), tr("Eximus spawn far more often: Arson, Blitz and Jade Light only.").into()),
        "HardShell" => (tr("Eximus Cabal: Frozen Guardians"), tr("Eximus spawn far more often: Arctic, Energy Leech and Guardian only.").into()),
        "FreezeInShoot" => (tr("Eximus Cabal: Frozen Light"), tr("Eximus spawn far more often: Arctic, Energy Leech and Jade Light only.").into()),
        // Penances.
        "FieryTrail" => (tr("Fire Trails"), tr("Enemies leave trails of fire that burn Tenno and allies.").into()),
        "Sunlight" => (tr("Sol's Fury"), tr("Enemies emit a damaging light aura that hurts Tenno and allies who enter it.").into()),
        "GiantRealm" => (tr("Gigantism"), tr("Enemies are larger and slower.").into()),
        "JumpSmash" => (tr("Head Stompers"), tr("Enemies are smaller and take massively increased damage from being jumped on.").into()),
        "FireChain" => (tr("Chains of Fire"), tr("Enemies are linked by flaming beams that burn on contact.").into()),
        "GlassMaker" => (
            tr("Glassmaker Cephalites"),
            tr("Void tears turn enemies to glass, immortal until the glass shards on their body are destroyed.").into(),
        ),
        "Escapist" => (tr("Sneaky Retreats"), tr("At half health, enemies turn invulnerable for a short time and teleport away.").into()),
        "Juggernauts" => (
            tr("Flaming Juggernauts"),
            tr("All enemies are Juggernaut Demolishers, with extreme damage resistance and an ability-purging pulse.").into(),
        ),
        "NecroMechNormal" => (tr("Necramechs"), tr("All enemies are Rogue Necramechs (Voidrig or Bonewidow).").into()),
        "NecroMechWeakpoints" => (
            tr("Necramechs: Only Weak Points Are Vulnerable"),
            tr("All enemies are Rogue Necramechs that heavily resist damage outside their weak spots.").into(),
        ),
        "MechCombatOnly" => (
            tr("Vilcor's Revenge"),
            tr("You fight in your Necramech, and all enemies are Rogue Necramechs (Voidrig or Bonewidow).").into(),
        ),
        "NullifierOnly" => (tr("Total Nullification"), tr("All enemies are Nullifiers and Scrambus.").into()),
        "BallonParty" => (tr("Balloon Party"), tr("All enemies are Scaldra balloons.").into()),
        "Manics" => (tr("Manic Mania"), tr("All enemies are Manics.").into()),
        "Sentients" => (tr("Tau's Revenge"), tr("All enemies are Sentients, except Power Carriers.").into()),
        "ArbitrationDrones" => (tr("Arbitration Drones"), tr("Enemies are protected by Arbitration Shield Drones.").into()),
        "FieryTrailRollers" => (tr("Fireball Rollers"), tr("All enemies are Rollers that leave trails of fire.").into()),
        "HeadShotsOnly" => (tr("Only Weak Points Are Vulnerable"), tr("Enemies heavily resist damage outside their weak spots.").into()),
        "HordeWeakpoints" => (
            tr("Weakpoint Horde"),
            tr("Enemies heavily resist damage outside their weak spots and swarm you with melee attacks.").into(),
        ),
        "RangedArcadiaOnly" => (tr("Bubble Blasters"), tr("All enemies are ranged, and their projectiles become large, slow spheres.").into()),
        "SpicyKnife" => (
            tr("Bomb Defusal"),
            tr("Players glow with Heat and explode after 15 seconds, dealing massive damage. Kills delay the explosion.").into(),
        ),
        "UnseenFoes" => (tr("Hidden Threats"), tr("Enemies are invisible and take no damage until they attack or are approached.").into()),
        "HeavyWeaponsOnly" => (
            tr("Foes Vulnerable to Archguns"),
            tr("Enemies heavily resist damage not dealt by Archguns. Imperators spawn in the arena.").into(),
        ),
        "GrenadesOnly" => (tr("Foes Vulnerable to Amphors"), tr("Enemies heavily resist damage not dealt by Amphors, which spawn regularly.").into()),
        "RocketsOnly" => (
            tr("Foes Vulnerable to Rockets"),
            tr("Enemies heavily resist damage not dealt by Rockets. Thermian RPGs spawn regularly and carry over to later Infernums.").into(),
        ),
        // Environmental hazards (with `NC_`, on floors without enemies).
        "PoisonGas" => (tr("Chemical Warfare"), tr("Poison gas fills the arena, dealing Toxin damage. Enemies drop safe zones.").into()),
        "Darkness" => (tr("Sol Banished"), tr("The lights are off.").into()),
        "SpikeCeiling" => (tr("Falling Debris"), tr("Debris falls from the ceiling, damaging anything underneath.").into()),
        "VoidAberration" => (
            tr("Vampyric Liminus"),
            tr("Slow, immortal Liminus drain 150 Health (750 from Overguard) and 25 Energy per second from allies within 5 meters. The lights are off.").into(),
        ),
        "NarmerPhobia" => (
            tr("Narmer Deacons"),
            tr("Deacons slow players in their view; they have no health and can't be killed. The lights are off.").into(),
        ),
        "MineField" => (tr("Minefield"), tr("Stasis Mines are scattered across the arena.").into()),
        "SecuritySpin" => (tr("Laser Limbo"), tr("A laser grid periodically appears and rotates around its base, damaging players caught in it.").into()),
        "SlipAndSlide" => (tr("Frictionless"), tr("Friction is greatly reduced for Tenno.").into()),
        _ => return (fluffyframe_core::config::game_tables::split_camel(tag), None),
    };
    (name.to_string(), Some(desc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_get_names_and_descriptions() {
        assert_eq!(challenge("FireAndIce").0, "Eximus Cabal: Fire & Ice");
        // Enemy-free variants keep the hazard's name and say there are no enemies.
        let (name, desc) = challenge("NC_Darkness");
        assert_eq!((name.as_str(), desc.as_deref()), ("Sol Banished", Some("The lights are off. No enemies.")));
        // Tags this table doesn't know read as words, without a description.
        assert_eq!(challenge("SomeNewThing"), ("Some New Thing".to_string(), None));
    }
}
