//! Bounty details the world state doesn't spell out.
//!
//! Zariman, Cavia, Hex and Fornax bounties appear in the world state only as a seed
//! the game expands itself. The same draw is made here (after browse.wf's oracle,
//! `bounty-cycle.pluto`) from the game's job manifests, which list each board's
//! nodes and every level's possible challenges. The community export's English
//! text turns challenges into a task and gives open-world jobs their in-game names.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use anyhow::Context;
use serde::Deserialize;
use serde_json::Value;

use super::game_rng::Rng;
use super::world_state::BountySeed;
use super::{http, json_cache};
use crate::config::constants::{FORNAX_MANIFEST_BASE, JOB_MANIFEST_BASE, JOB_MANIFEST_TTL, PEP_BASE, PEP_TTL};
use crate::config::game_tables::{faction_label, fornax_challenge, split_camel, title_case};

/// Each seeded board's syndicate tag and job manifest.
const BOARDS: [(&str, &str); 3] = [
    ("ZarimanSyndicate", "ZarimanJobManifest.json"),
    ("EntratiLabSyndicate", "EntratiLabsJobManifest.json"),
    (HEX, "WF1999JobManifest.json"),
];
/// Fornax has a board per hub, each drawn like the Zariman's from the same seed.
const FORNAX: &str = "TauFornaxSyndicate";
/// Hub, its name in the game files, and the draws skipped before its board.
pub(super) const FORNAX_HUBS: [(&str, &str, u32); 3] = [
    ("Manifold 90-BF", "Docks", 0),
    ("Elder Rustgarden", "Junkyard", RUSTGARDEN_SKIP),
    ("Lastbloom Lounge", "Casino", 0),
];
/// Draws the game makes before Elder Rustgarden's board. Found by matching in-game
/// boards; why it makes them is unknown, so a game update may change the number.
const RUSTGARDEN_SKIP: u32 = 30;
/// The one board whose missions come with an ally.
const HEX: &str = "HexSyndicate";

/// In the game's order: the shuffle starts from it.
const ALLIES: [&str; 6] = ["Amir", "Aoi", "Arthur", "Eleanor", "Lettie", "Quincy"];
/// Allies the game keeps off a node; the draw swaps them with the next one.
const KEPT_OFF: [(&str, &str); 6] = [
    ("SolNode856", "Arthur"),
    ("SolNode852", "Lettie"),
    ("SolNode851", "Amir"),
    ("SolNode850", "Eleanor"),
    ("SolNode853", "Aoi"),
    ("SolNode854", "Quincy"),
];
/// Hex nodes that may sit a rotation out, as there are more nodes than allies.
const SPARE_NODES: [&str; 4] = ["SolNode851", "SolNode852", "SolNode853", "SolNode854"];
/// Where the Hex's last bounty, past the allies' ones, can be.
const LICH_NODES: [&str; 3] = ["SolNode852", "SolNode850", "SolNode854"];

/// One of the seeded bounties (Zariman, Cavia, Hex, Fornax).
#[derive(Debug, Clone, PartialEq)]
pub struct SeededBounty {
    pub node: String,
    /// The hub offering it, where a faction has several.
    pub hub: Option<&'static str>,
    /// Added to the node's enemy levels.
    pub level_up: u32,
    /// What it pays on top of its drop table.
    pub standing: u32,
    /// Challenge name: "Efficient Extermination".
    pub title: String,
    /// What to do: "Complete mission in under 6 minutes". Empty if the export lacks it.
    pub task: String,
    /// Hex protoframe that joins the mission: "Lettie".
    pub ally: Option<&'static str>,
}

#[derive(Debug, Clone, Default)]
pub struct BountyBook {
    /// The rotation `seeded` is for; the world state moving on makes the book outdated.
    pub rotation: Option<BountySeed>,
    /// Who the Zariman bounties fight this rotation ("Grineer").
    pub zariman_faction: Option<String>,
    /// Syndicate tag → its bounties, in board order.
    pub seeded: HashMap<String, Vec<SeededBounty>>,
    /// Open-world job type → in-game name ("Cull The Enemy").
    pub job_names: HashMap<String, String>,
}

/// English text for the language keys the exports point at.
struct Text {
    dict: HashMap<String, String>,
    challenges: Value,
}

impl Text {
    fn get(&self, key: &str) -> Option<&str> {
        self.dict.get(key).map(String::as_str).filter(|t| !t.is_empty())
    }

    /// (name, task) for a challenge; the task is the description's last line
    /// with its `|COUNT|` filled in, as the game shows it.
    fn challenge(&self, path: &str) -> (String, String) {
        let c = &self.challenges[path];
        let key = |k: &str| c.get(k).and_then(Value::as_str).and_then(|k| self.get(k));
        if let (None, Some((name, task))) = (key("name"), fornax_challenge(challenge_kind(path), difficulty(path))) {
            return (name.to_string(), task);
        }
        let fallback = || split_camel(path.rsplit('/').next().unwrap_or(path).trim_end_matches("Challenge"));
        let count = c.get("requiredCount").and_then(Value::as_u64).unwrap_or(1);
        let task = key("description").and_then(|d| d.lines().last()).map(|d| d.replace("|COUNT|", &count.to_string()));
        (key("name").map_or_else(fallback, str::to_string), task.unwrap_or_default())
    }
}

/// A job manifest, as far as the draw needs it.
#[derive(Deserialize)]
struct Manifest {
    data: Board,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Board {
    challenge_mission_nodes: Vec<String>,
    /// One per bounty, in board order.
    challenge_mission_difficulty_tiers: Vec<Tier>,
}

#[derive(Deserialize)]
struct Tier {
    #[serde(rename = "enemyLevelModifier", default)]
    level_up: u32,
    #[serde(rename = "xpAmount", default)]
    standing: u32,
    challenges: Vec<Pool>,
}

/// Challenges a tier can ask for on a node (any, if empty), against a faction if `check_faction`.
#[derive(Deserialize)]
struct Pool {
    #[serde(rename = "Node")]
    node: String,
    #[serde(rename = "CheckFaction")]
    check_faction: u8,
    #[serde(rename = "Faction", default)]
    faction: String,
    challenges: Vec<String>,
}

#[derive(Debug, PartialEq)]
struct Mission<'a> {
    node: &'a str,
    challenge: &'a str,
    ally: Option<&'static str>,
}

/// Who holds the Zariman during a rotation.
fn zariman_faction(seed: u64) -> &'static str {
    if seed & 1 == 0 { "FC_GRINEER" } else { "FC_CORPUS" }
}

/// A challenge's name without its difficulty, by which the board avoids repeats.
fn challenge_kind(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    let end = ["Easy", "VeryHard", "Hard", "Challenge"].iter().find_map(|suffix| name.find(suffix));
    &name[..end.unwrap_or(name.len())]
}

/// A challenge's difficulty by its name, 0 to 3. The second has no word for it.
fn difficulty(path: &str) -> usize {
    let name = path.rsplit('/').next().unwrap_or(path);
    [(3, "VeryHard"), (2, "Hard"), (0, "Easy")].iter().find(|(_, word)| name.contains(word)).map_or(1, |(level, _)| *level)
}

/// The board the game draws from `seed`, `skip` draws in. Every draw moves the generator, so their
/// order is the game's.
fn draw(board: &Board, seed: u64, skip: u32, with_allies: bool) -> crate::Result<Vec<Mission<'_>>> {
    let faction = zariman_faction(seed);
    let mut rng = Rng(seed);
    rng.skip(skip);
    let mut nodes: Vec<&str> = board.challenge_mission_nodes.iter().map(String::as_str).collect();
    rng.shuffle(&mut nodes);
    let extra_nodes = if with_allies { LICH_NODES.to_vec() } else { nodes.clone() };

    let mut allies = Vec::new();
    if with_allies {
        allies.extend(ALLIES);
        if allies.len() < nodes.len() {
            let mut spare = SPARE_NODES;
            rng.shuffle(&mut spare);
            for out in spare {
                if allies.len() >= nodes.len() {
                    break;
                }
                nodes.retain(|n| *n != out);
            }
        }
        rng.shuffle(&mut allies);
        for (i, node) in nodes.iter().enumerate().take(allies.len()) {
            if KEPT_OFF.contains(&(*node, allies[i])) {
                allies.swap(i, (i + 1) % ALLIES.len());
            }
        }
    }

    let mut seen = HashSet::new();
    let mut missions = Vec::new();
    for (i, tier) in board.challenge_mission_difficulty_tiers.iter().enumerate() {
        let (node, ally) = match nodes.get(i) {
            Some(n) => (*n, allies.get(i).copied()),
            None => (rng.choose(&extra_nodes).context("job manifest lists no nodes")?, None),
        };
        let (repeats, fresh): (Vec<&str>, Vec<&str>) = tier
            .challenges
            .iter()
            .filter(|p| (p.node.is_empty() || p.node == node) && (p.check_faction == 0 || p.faction == faction))
            .flat_map(|p| p.challenges.iter().map(String::as_str))
            .partition(|c| seen.contains(challenge_kind(c)));
        let challenge = rng.choose(if fresh.is_empty() { &repeats } else { &fresh }).with_context(|| format!("no challenge for bounty {} on {node}", i + 1))?;
        seen.insert(challenge_kind(challenge));
        missions.push(Mission { node, challenge, ally });
    }
    Ok(missions)
}

fn parse_job_names(bounties: &Value, text: &Text) -> HashMap<String, String> {
    bounties
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(job, b)| Some((job.clone(), title_case(text.get(b.get("name")?.as_str()?)?))))
        .collect()
}

fn cached(name: &str, url: &str, ttl: Duration) -> crate::Result<String> {
    json_cache::fetch_cached(name, ttl, || http::get_text(url))
}

fn pep(file: &str) -> crate::Result<Value> {
    Ok(serde_json::from_str(&cached(&format!("pep/{file}"), &format!("{PEP_BASE}{file}"), PEP_TTL)?)?)
}

fn manifest(base: &str, file: &str) -> crate::Result<Board> {
    let json = cached(&format!("job-manifests/{file}"), &format!("{base}{file}"), JOB_MANIFEST_TTL)?;
    let manifest: Manifest = serde_json::from_str(&json).with_context(|| format!("parse {file}"))?;
    Ok(manifest.data)
}

fn bounties(board: &Board, seed: u64, skip: u32, with_allies: bool, hub: Option<&'static str>, text: &Text) -> crate::Result<Vec<SeededBounty>> {
    let missions = draw(board, seed, skip, with_allies)?;
    let tiers = &board.challenge_mission_difficulty_tiers;
    Ok(missions
        .iter()
        .zip(tiers)
        .map(|(m, tier)| {
            let (title, task) = text.challenge(m.challenge);
            SeededBounty { node: m.node.to_string(), hub, level_up: tier.level_up, standing: tier.standing, title, task, ally: m.ally }
        })
        .collect())
}

/// Fornax manifests end with the quest's own jobs, which no node of the board can have.
fn drop_quest_tiers(board: &mut Board) {
    let nodes = &board.challenge_mission_nodes;
    board.challenge_mission_difficulty_tiers.retain(|t| t.challenges.iter().any(|p| p.node.is_empty() || nodes.contains(&p.node)));
}

fn fornax(seed: u64, text: &Text) -> crate::Result<Vec<SeededBounty>> {
    let mut list = Vec::new();
    for (hub, name, skip) in FORNAX_HUBS {
        let mut board = manifest(FORNAX_MANIFEST_BASE, &format!("Tau{name}JobManifest.json"))?;
        drop_quest_tiers(&mut board);
        list.extend(bounties(&board, seed, skip, false, Some(hub), text).with_context(|| format!("draw {hub} bounties"))?);
    }
    Ok(list)
}

/// Works out `rotation`'s boards. The manifests and the export text are cached
/// downloads; without a rotation the book has only the job names.
pub fn load(rotation: Option<BountySeed>) -> crate::Result<BountyBook> {
    let text = Text { dict: serde_json::from_value(pep("dict.en.json")?)?, challenges: pep("ExportChallenges.json")? };
    let mut book = BountyBook { rotation, job_names: parse_job_names(&pep("ExportBounties.json")?, &text), ..Default::default() };
    let Some(BountySeed { seed, .. }) = rotation else { return Ok(book) };
    book.zariman_faction = Some(faction_label(zariman_faction(seed)));
    for (tag, file) in BOARDS {
        let board = manifest(JOB_MANIFEST_BASE, file)?;
        let list = bounties(&board, seed, 0, tag == HEX, None, &text).with_context(|| format!("draw {tag} bounties"))?;
        book.seeded.insert(tag.to_string(), list);
    }
    // From a source of its own, so its failing leaves the other boards.
    match fornax(seed, &text) {
        Ok(list) => {
            book.seeded.insert(FORNAX.to_string(), list);
        }
        Err(e) => log::warn!("Fornax bounties: {e:#}"),
    }
    Ok(book)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::game_tables::fornax_mission;

    fn text() -> Text {
        let dict = [
            ("/Ch/FastName", "Efficient Extermination"),
            ("/Ch/FastDesc", "Bonus objective\r\nComplete mission in under |COUNT| minutes"),
            ("/Jobs/CullName", "CULL THE ENEMY"),
        ];
        Text {
            dict: dict.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            challenges: serde_json::json!({ "/C/Fast": { "name": "/Ch/FastName", "description": "/Ch/FastDesc", "requiredCount": 6 } }),
        }
    }

    fn board(nodes: &[&str], tiers: Value) -> Board {
        serde_json::from_value(serde_json::json!({ "ChallengeMissionNodes": nodes, "ChallengeMissionDifficultyTiers": tiers })).unwrap()
    }

    /// Small boards; the expected draws are from the oracle's own code.
    #[test]
    fn zariman_draw_matches_the_oracle() {
        let any = |c: [&str; 2]| serde_json::json!({ "Node": "", "CheckFaction": 0, "challenges": c });
        let against = |f: &str, c: &str| serde_json::json!({ "Node": "SolNode230", "CheckFaction": 1, "Faction": f, "challenges": [c] });
        let board = board(&["SolNode230", "SolNode231"], serde_json::json!([
            { "challenges": [
                any(["/Z/CacheChallenge", "/Z/RiftsEasyChallenge"]),
                against("FC_GRINEER", "/Z/KillGrineerEasyChallenge"),
                against("FC_CORPUS", "/Z/KillCorpusEasyChallenge"),
            ] },
            { "challenges": [any(["/Z/CacheChallenge", "/Z/RiftsChallenge"])] },
            { "challenges": [any(["/Z/CacheHardChallenge", "/Z/RiftsVeryHardChallenge"])] },
        ]));
        let drawn = |seed| draw(&board, seed, 0, false).unwrap().iter().map(|m| (m.node, m.challenge)).collect::<Vec<_>>();
        // An odd seed: Corpus. The third bounty is past the nodes, so it revisits one.
        assert_eq!(drawn(5), [("SolNode230", "/Z/KillCorpusEasyChallenge"), ("SolNode231", "/Z/CacheChallenge"), ("SolNode231", "/Z/RiftsVeryHardChallenge")]);
        // No kind repeats until both were used.
        assert_eq!(drawn(8), [("SolNode230", "/Z/CacheChallenge"), ("SolNode231", "/Z/RiftsChallenge"), ("SolNode231", "/Z/CacheHardChallenge")]);
    }

    #[test]
    fn hex_draw_matches_the_oracle() {
        let tier = serde_json::json!({ "challenges": [{ "Node": "", "CheckFaction": 0, "challenges": ["/V/Props"] }] });
        let board = board(&["SolNode850", "SolNode851", "SolNode852", "SolNode853", "SolNode854", "SolNode856", "SolNode858"], vec![tier; 7].into());
        let drawn: Vec<_> = draw(&board, 1, 0, true).unwrap().iter().map(|m| (m.node, m.ally)).collect();
        assert_eq!(drawn, [
            ("SolNode853", Some("Arthur")),
            ("SolNode854", Some("Lettie")),
            ("SolNode858", Some("Aoi")),
            ("SolNode850", Some("Amir")),
            ("SolNode856", Some("Quincy")),
            ("SolNode851", Some("Eleanor")),
            ("SolNode850", None),
        ]);
    }

    #[test]
    fn a_board_without_challenges_is_an_error() {
        assert!(draw(&board(&["SolNode230"], serde_json::json!([{ "challenges": [] }])), 1, 0, false).is_err());
    }

    /// A quest job is on a node of its own or has no challenges; neither is on the board.
    #[test]
    fn fornax_boards_leave_out_quest_jobs() {
        let pool = |node: &str, c: &str| serde_json::json!({ "Node": node, "CheckFaction": 0, "challenges": [c] });
        let mut board = board(&["TauNode113"], serde_json::json!([
            { "enemyLevelModifier": 10, "xpAmount": 2000, "challenges": [pool("TauNode113", "/T/TauFastCompleteHardChallenge")] },
            { "enemyLevelModifier": 0, "challenges": [] },
            { "enemyLevelModifier": 0, "challenges": [pool("DocksQuestBountyA", "/T/TauFastCompleteQuestChallenge")] },
        ]));
        drop_quest_tiers(&mut board);
        let list = bounties(&board, 1, 0, false, Some("Manifold 90-BF"), &text()).unwrap();
        assert_eq!(list, [SeededBounty {
            node: "TauNode113".into(),
            hub: Some("Manifold 90-BF"),
            level_up: 10,
            standing: 2000,
            title: "Rush Order".into(),
            task: "Complete the mission in 6 minutes".into(),
            ally: None,
        }]);
    }

    /// Boards read in game on 2027-01-01, each from its rotation's seed.
    #[test]
    fn rustgarden_draw_matches_the_game() {
        let tier = |level: &str| {
            let pool = |node: &str, kinds: &[&str]| {
                let challenges: Vec<_> = kinds.iter().map(|k| format!("/T/Tau{k}{level}Challenge")).collect();
                serde_json::json!({ "Node": node, "CheckFaction": 0, "challenges": challenges })
            };
            serde_json::json!({ "challenges": [
                pool("TauNode121", &["RacketLoseChipsOnDamage", "RacketKillThieves", "FastComplete", "KillWithSlotMachineWeapon", "CasinoUseSlotMachine"]),
                pool("TauNode123", &["SpyAvoidHackingWrongVault", "FastComplete", "KillWithSlotMachineWeapon", "CasinoUseSlotMachine"]),
                pool("TauNode103", &["AssassinationFastComplete"]),
                pool("TauNode105", &["CascadeBelowHalf", "CascadeProtectPillars", "KillWithSlotMachineWeapon", "CasinoUseSlotMachine"]),
            ] })
        };
        let board = board(&["TauNode121", "TauNode123", "TauNode103", "TauNode105"], ["Easy", "", "Hard", "VeryHard"].map(tier).to_vec().into());
        let boards = [
            (71622, [("Spy", "Rush Order"), ("Racket", "Easy Come, Easy Go"), ("Void Cascade", "Call the Cleaner"), ("Assassination", "Expedited Elimination")]),
            (65240, [("Racket", "Easy Come, Easy Go"), ("Void Cascade", "Aging Infrastructure"), ("Spy", "Rush Order"), ("Assassination", "Expedited Elimination")]),
            (28765, [("Racket", "Slippery Chips"), ("Assassination", "Expedited Elimination"), ("Void Cascade", "Winning Spree"), ("Spy", "Zero Margin")]),
            (18480, [("Void Cascade", "Winning Spree"), ("Racket", "Easy Come, Easy Go"), ("Spy", "Business & Pleasure"), ("Assassination", "Expedited Elimination")]),
        ];
        for (seed, expected) in boards {
            let missions = draw(&board, seed, RUSTGARDEN_SKIP, false).unwrap();
            let drawn: Vec<_> = missions.iter().map(|m| (fornax_mission(m.node).unwrap(), fornax_challenge(challenge_kind(m.challenge), 0).unwrap().0)).collect();
            assert_eq!(drawn, expected, "seed {seed}");
        }
    }

    #[test]
    fn challenge_text() {
        let text = text();
        assert_eq!(text.challenge("/C/Fast"), ("Efficient Extermination".into(), "Complete mission in under 6 minutes".into()));
        // A challenge the export lacks still gets a readable name.
        assert_eq!(text.challenge("/C/KillFromAboveChallenge").0, "Kill From Above");
        assert_eq!(text.challenge("/T/TauKillEximusChallenge"), ("One For One".into(), "Kill 10 Eximus".into()));
        assert_eq!(text.challenge("/T/TauKillEximusVeryHardChallenge").1, "Kill 20 Eximus");
        // An uncertain target isn't shown.
        assert_eq!(text.challenge("/T/TauRacketKillThievesEasyChallenge").1, "Kill Drowner thieves");
    }

    #[test]
    fn names_open_world_jobs() {
        let bounties = serde_json::json!({ "/Jobs/Cull": { "name": "/Jobs/CullName" }, "/Jobs/Unnamed": { "name": "/Jobs/Missing" } });
        let names = parse_job_names(&bounties, &text());
        assert_eq!(names.get("/Jobs/Cull").map(String::as_str), Some("Cull The Enemy"));
        assert!(!names.contains_key("/Jobs/Unnamed"));
    }
}
