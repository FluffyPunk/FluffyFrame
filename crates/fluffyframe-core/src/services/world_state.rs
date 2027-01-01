//! World state (original: `services/worldStateFetch.ts`, `worldStateParser.ts`,
//! `worldStateSteelPath.ts`, `src/lib/world/*`).
//!
//! Reads DE's raw `worldState.php` and resolves node/item names through the item
//! database, so no third-party parser is involved.

use anyhow::Context;
use chrono::{DateTime, Duration, TimeZone, Utc};
use serde_json::Value;

use super::http;
use super::inventory::de_date;
use super::item_database::{ItemDb, fallback_name, store_item_path};
use crate::config::constants::WORLD_STATE_URL;
use crate::config::game_tables::{self, split_camel, title_case};

#[derive(Debug, Clone)]
pub struct Fissure {
    pub tier: String,
    pub mission_type: String,
    pub node: String,
    pub node_id: String,
    pub steel_path: bool,
    pub storm: bool,
    pub expiry: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct BaroItem {
    pub unique_name: String,
    pub name: String,
    pub ducats: Option<u32>,
    pub credits: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct VoidTrader {
    pub location: String,
    pub activation: Option<DateTime<Utc>>,
    pub expiry: Option<DateTime<Utc>>,
    pub inventory: Vec<BaroItem>,
}

impl VoidTrader {
    pub fn is_active(&self, now: DateTime<Utc>) -> bool {
        self.activation.is_some_and(|a| a <= now) && self.expiry.is_some_and(|e| e > now)
    }
}

#[derive(Debug, Clone)]
pub struct SortieMission {
    pub node: String,
    pub mission_type: String,
    pub modifier: String,
}

#[derive(Debug, Clone)]
pub struct Sortie {
    /// World state `_id`; the inventory's last reward names it once it's done.
    pub id: String,
    pub boss: String,
    pub expiry: Option<DateTime<Utc>>,
    pub missions: Vec<SortieMission>,
}

/// Elite Deep (`CT_LAB`) or Temporal (`CT_HEX`) Archimedea for the week.
#[derive(Debug, Clone)]
pub struct Archimedea {
    pub temporal: bool,
    pub missions: Vec<ArchimedeaMission>,
    /// Personal modifiers ("Variables").
    pub personal: Vec<Modifier>,
    pub expiry: Option<DateTime<Utc>>,
}

impl Archimedea {
    /// Every deviation, risk and personal modifier, for naming them.
    pub fn modifiers_mut(&mut self) -> impl Iterator<Item = &mut Modifier> {
        self.missions.iter_mut().flat_map(|m| std::iter::once(&mut m.deviation).chain(m.risks.iter_mut())).chain(self.personal.iter_mut())
    }
}

#[derive(Debug, Clone)]
pub struct ArchimedeaMission {
    pub mission_type: String,
    pub deviation: Modifier,
    /// Elite (`CD_HARD`) risks.
    pub risks: Vec<Modifier>,
}

/// An Archimedea deviation, risk or personal modifier. The world state gives only
/// the tag; the data worker names it from WFCD (`wfcd_text::modifier_text`).
#[derive(Debug, Clone, Default)]
pub struct Modifier {
    pub tag: String,
    /// English name; the tag as words until WFCD's name is known.
    pub name: String,
    /// English description; empty until WFCD's is known.
    pub desc: String,
}

impl Modifier {
    fn from_tag(tag: &str) -> Self {
        Self { tag: tag.to_string(), name: modifier_name(tag), desc: String::new() }
    }
}

/// The week's Descendia floors.
#[derive(Debug, Clone)]
pub struct Descendia {
    /// (floor, challenge type, challenge tag) in floor order. The tag is DE's as is
    /// ("FireAndIce", "NC_Darkness"): the interface names and describes it.
    pub floors: Vec<(u32, String, String)>,
    pub expiry: Option<DateTime<Utc>>,
}

/// One 1999 calendar day's reward choice (pick one of `choices`).
#[derive(Debug, Clone)]
pub struct CalendarReward {
    /// Day of the year 1999 (1-based), as the calendar counts it.
    pub day: u32,
    pub choices: Vec<CalendarChoice>,
}

#[derive(Debug, Clone)]
pub struct CalendarChoice {
    pub name: String,
    pub unique_name: String,
    /// Icon URL, when one is known.
    pub icon: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Calendar {
    pub season: String,
    pub rewards: Vec<CalendarReward>,
    pub expiry: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct NightwaveChallenge {
    pub title: String,
    pub kind: &'static str,
    pub standing: u32,
    pub expiry: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct Nightwave {
    pub season: i64,
    pub expiry: Option<DateTime<Utc>>,
    pub challenges: Vec<NightwaveChallenge>,
}

/// What a mission pays: items with their counts (English names; the interface
/// translates each), and credits.
#[derive(Debug, Clone, Default)]
pub struct Reward {
    pub items: Vec<(u64, String)>,
    pub credits: u64,
}

impl Reward {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.credits == 0
    }
}

#[derive(Debug, Clone)]
pub struct Invasion {
    pub node: String,
    pub attacker: String,
    pub defender: String,
    pub attacker_reward: Reward,
    pub defender_reward: Reward,
    /// 0..1 attacker progress.
    pub progress: f64,
}

#[derive(Debug, Clone)]
pub struct Bounty {
    /// World state tag (`CetusSyndicate`).
    pub tag: String,
    pub syndicate: String,
    pub expiry: Option<DateTime<Utc>>,
    pub jobs: Vec<BountyJob>,
}

#[derive(Debug, Clone)]
pub struct BountyJob {
    /// `jobType`, for its in-game name (see `bounty_cycle`); empty for vaults.
    pub job_type: String,
    pub name: String,
    pub min_level: u32,
    pub max_level: u32,
    pub mastery_req: u32,
    /// Reward rotation (`A`/`B`/`C`) from the job's reward table.
    pub rotation: Option<char>,
    /// Deimos Isolation Vault.
    pub vault: bool,
}

/// The rotation the Zariman, Cavia and Hex bounties share: the world state gives
/// only its seed, which `bounty_cycle` expands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BountySeed {
    pub seed: u64,
    pub expiry: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct Alert {
    pub node: String,
    pub mission_type: String,
    pub faction: String,
    pub min_level: u32,
    pub max_level: u32,
    pub reward: Reward,
    /// The first reward item, for its icon.
    pub reward_item: Option<String>,
    pub expiry: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct Circuit {
    pub normal: Vec<String>,
    pub steel_path: Vec<String>,
    pub expiry: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct DarvoDeal {
    pub unique_name: String,
    pub name: String,
    pub original_price: u32,
    pub sale_price: u32,
    pub discount: u32,
    pub total: u32,
    pub sold: u32,
    pub expiry: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct ResurgenceItem {
    pub unique_name: String,
    pub name: String,
    pub aya: u32,
}

#[derive(Debug, Clone)]
pub struct PrimeResurgence {
    pub expiry: Option<DateTime<Utc>>,
    /// Warframes and weapons on offer (bundles and cosmetics left out).
    pub featured: Vec<ResurgenceItem>,
    pub total_offers: usize,
}

#[derive(Debug, Clone)]
pub struct SteelPathHonors {
    pub reward: &'static str,
    pub cost: u32,
    pub expiry: DateTime<Utc>,
}

/// Teshin's weekly rotating offer (original: `services/worldStateSteelPath.ts`).
const STEEL_PATH_ROTATION: [(&str, u32); 8] = [
    ("Umbra Forma Blueprint", 150),
    ("50,000 Kuva", 55),
    ("Kitgun Riven Mod", 75),
    ("3x Forma", 75),
    ("Zaw Riven Mod", 75),
    ("30,000 Endo", 150),
    ("Rifle Riven Mod", 75),
    ("Shotgun Riven Mod", 75),
];

pub fn steel_path_honors(now: DateTime<Utc>) -> SteelPathHonors {
    let epoch = Utc.with_ymd_and_hms(2020, 11, 16, 0, 0, 0).unwrap();
    let secs = (now - epoch).num_seconds().max(0);
    let idx = (secs % (8 * 7 * 86_400)) / (7 * 86_400);
    let (reward, cost) = STEEL_PATH_ROTATION[idx as usize % 8];
    SteelPathHonors { reward, cost, expiry: next_weekly_reset(now) }
}

/// A weapon an adversary vendor stocks. `unique_name` is `None` when the item
/// database has no weapon by that name (exports not loaded yet, or a rename).
#[derive(Debug, Clone)]
pub struct VendorItem {
    pub name: &'static str,
    pub unique_name: Option<String>,
}

/// Ergo Glast's or Eleanor's current stock (original: `config/shared/vendorRotation.ts`,
/// `src/lib/world/dailiesLive.ts`). The world state carries nothing for either, so
/// both run on the wiki's fixed 4-day UTC grids.
#[derive(Debug, Clone)]
pub struct VendorStock {
    /// Eleanor's batch letter; Ergo Glast has only one stock.
    pub batch: Option<char>,
    pub items: Vec<VendorItem>,
    pub rotates_at: DateTime<Utc>,
}

const VENDOR_ROTATION_DAYS: i64 = 4;

/// Ergo Glast always sells all five; the 4-day tick only rerolls their elements.
const TENET_MELEE_STOCK: [&str; 5] = ["Tenet Agendus", "Tenet Exec", "Tenet Ferrox", "Tenet Grigori", "Tenet Livia"];
const CODA_BATCH_A: [&str; 7] =
    ["Coda Hema", "Coda Sporothrix", "Coda Catabolyst", "Coda Pox", "Dual Coda Torxica", "Coda Mire", "Coda Motovore"];
const CODA_BATCH_B: [&str; 7] =
    ["Coda Bassocyst", "Coda Bubonico", "Coda Synapse", "Coda Tysis", "Coda Caustacyst", "Coda Hirudo", "Coda Pathocyst"];

/// The 4-day period `now` falls in, counted from `anchor` (negative before it),
/// and the start of the next one. An instant on a boundary opens its period.
fn vendor_period(now: DateTime<Utc>, anchor: DateTime<Utc>) -> (i64, DateTime<Utc>) {
    let period = Duration::days(VENDOR_ROTATION_DAYS);
    let index = (now - anchor).num_seconds().div_euclid(period.num_seconds());
    (index, anchor + period * (index + 1) as i32)
}

/// Exact-name lookup restricted to equipment, so blueprints and parts sharing the
/// weapon's name don't win.
fn vendor_items(names: &[&'static str], db: &ItemDb) -> Vec<VendorItem> {
    names
        .iter()
        .map(|&name| VendorItem {
            name,
            unique_name: db.items.values().find(|i| i.kind.is_equipment() && i.name == name).map(|i| i.unique_name.clone()),
        })
        .collect()
}

/// Ergo Glast's Tenet melees, on the wiki grid anchored 2015-12-03 00:00 UTC.
pub fn ergo_glast_stock(now: DateTime<Utc>, db: &ItemDb) -> VendorStock {
    let (_, rotates_at) = vendor_period(now, Utc.with_ymd_and_hms(2015, 12, 3, 0, 0, 0).unwrap());
    VendorStock { batch: None, items: vendor_items(&TENET_MELEE_STOCK, db), rotates_at }
}

/// Eleanor alternates two fixed Coda batches on the grid anchored 2025-03-18 00:00 UTC:
/// even periods are Batch A, odd ones Batch B.
pub fn eleanor_stock(now: DateTime<Utc>, db: &ItemDb) -> VendorStock {
    let (index, rotates_at) = vendor_period(now, Utc.with_ymd_and_hms(2025, 3, 18, 0, 0, 0).unwrap());
    let (batch, names) = if index.rem_euclid(2) == 0 { ('A', &CODA_BATCH_A) } else { ('B', &CODA_BATCH_B) };
    VendorStock { batch: Some(batch), items: vendor_items(names, db), rotates_at }
}

/// Monday 00:00 UTC after `now`.
pub fn next_weekly_reset(now: DateTime<Utc>) -> DateTime<Utc> {
    use chrono::Datelike;
    let midnight = Utc.from_utc_datetime(&now.date_naive().and_hms_opt(0, 0, 0).unwrap());
    let wd = now.weekday().num_days_from_monday() as i64;
    midnight + Duration::days(7 - wd)
}

/// Next 00:00 UTC.
pub fn next_daily_reset(now: DateTime<Utc>) -> DateTime<Utc> {
    Utc.from_utc_datetime(&now.date_naive().and_hms_opt(0, 0, 0).unwrap()) + Duration::days(1)
}

/// Archon shard colour dropped by each archon.
pub fn archon_shard(boss: &str) -> &'static str {
    match boss {
        "Boreal" => "Azure",
        "Amar" => "Crimson",
        "Nira" => "Amber",
        _ => "",
    }
}

#[derive(Debug, Clone)]
pub struct Cycle {
    pub name: &'static str,
    pub state: &'static str,
    /// The state that follows at `ends_at`.
    pub next: &'static str,
    pub ends_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default)]
pub struct WorldState {
    pub fetched_at: Option<DateTime<Utc>>,
    pub fissures: Vec<Fissure>,
    pub void_trader: Option<VoidTrader>,
    pub sortie: Option<Sortie>,
    pub archon_hunt: Option<Sortie>,
    pub nightwave: Option<Nightwave>,
    pub invasions: Vec<Invasion>,
    pub bounties: Vec<Bounty>,
    pub bounty_seed: Option<BountySeed>,
    pub alerts: Vec<Alert>,
    pub cycles: Vec<Cycle>,
    pub daily_reset: Option<DateTime<Utc>>,
    pub weekly_reset: Option<DateTime<Utc>>,
    pub circuit: Option<Circuit>,
    pub darvo: Option<DarvoDeal>,
    pub prime_resurgence: Option<PrimeResurgence>,
    pub steel_path: Option<SteelPathHonors>,
    pub ergo_glast: Option<VendorStock>,
    pub eleanor: Option<VendorStock>,
    pub archimedea: Vec<Archimedea>,
    pub descendia: Option<Descendia>,
    pub calendar: Option<Calendar>,
    /// Today's Steel Path Incursion node labels (filled by the data worker from browse.wf).
    pub sp_incursions: Vec<String>,
    /// Acrithis's and Natahgasa's stock from the wiki (filled by the data worker).
    pub acrithis: Option<super::weekly::WikiStock>,
    pub natahgasa: Option<super::weekly::WikiStock>,
}

pub fn fetch_raw() -> crate::Result<Value> {
    let text = http::get_text(WORLD_STATE_URL)?;
    serde_json::from_str(&http::strip_control_chars(&text))
        .with_context(|| format!("parse world state from {WORLD_STATE_URL}"))
}

fn arr<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}
fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}
fn date(v: &Value, key: &str) -> Option<DateTime<Utc>> {
    v.get(key).and_then(de_date)
}

fn active<'a>(list: impl IntoIterator<Item = &'a Value, IntoIter: Clone>, now: DateTime<Utc>) -> Option<&'a Value> {
    let mut list = list.into_iter();
    let first = list.clone().next();
    list.find(|e| date(e, "Activation").is_none_or(|a| a <= now) && date(e, "Expiry").is_some_and(|x| x > now)).or(first)
}

/// An Archimedea modifier key as words ("FactionSwarm_Techrot" → "Faction Swarm Techrot").
pub(crate) fn modifier_name(key: &str) -> String {
    split_camel(&key.replace('_', " ")).split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn enum_tail(value: &str, prefix: &str) -> String {
    title_case(&value.strip_prefix(prefix).unwrap_or(value).replace('_', " "))
}

/// `.../SeasonDailyAimGlide` → "Aim Glide".
pub(crate) fn prettify_challenge(path: &str) -> (String, &'static str, u32) {
    let tail = path.rsplit('/').next().unwrap_or(path);
    let (rest, kind, standing) = if let Some(r) = tail.strip_prefix("SeasonWeeklyHard") {
        (r, "Elite Weekly", 7000)
    } else if let Some(r) = tail.strip_prefix("SeasonWeeklyPermanent") {
        (r, "Weekly", 4500)
    } else if let Some(r) = tail.strip_prefix("SeasonWeekly") {
        (r, "Weekly", 4500)
    } else if let Some(r) = tail.strip_prefix("SeasonDaily") {
        (r, "Daily", 1000)
    } else {
        (tail, "Challenge", 0)
    };
    (split_camel(rest), kind, standing)
}

fn reward(reward: &Value, db: &ItemDb) -> Reward {
    let mut items = Vec::new();
    for c in arr(reward, "countedItems") {
        items.push((c.get("ItemCount").and_then(Value::as_u64).unwrap_or(1), db.name(s(c, "ItemType"))));
    }
    for item in arr(reward, "items") {
        if let Some(path) = item.as_str() {
            items.push((1, db.name(&store_item_path(path))));
        }
    }
    Reward { items, credits: reward.get("credits").and_then(Value::as_u64).unwrap_or(0) }
}

/// Rotation letter from a bounty reward table (`…/TierCTableBRewards` → `B`).
fn reward_rotation(path: &str) -> Option<char> {
    let name = path.rsplit('/').next()?.strip_suffix("Rewards")?;
    let i = name.rfind("Table")?;
    name[i + 5..].chars().next().filter(|c| matches!(c, 'A'..='C'))
}

/// Open-world day/night cycles (original: `src/lib/world/*` cycle math).
pub fn cycles(now: DateTime<Utc>, cetus_expiry: Option<DateTime<Utc>>) -> Vec<Cycle> {
    let mut out = Vec::new();
    // Earth (and Cetus on it): 150 min cycle ending at the Ostron bounty expiry, last 50 min are night.
    if let Some(mut end) = cetus_expiry {
        while end <= now {
            end += Duration::minutes(150);
        }
        let night_start = end - Duration::minutes(50);
        let day = now < night_start;
        let (state, next, ends_at) = if day { ("Day", "Night", night_start) } else { ("Night", "Day", end) };
        out.push(Cycle { name: "Earth", state, next, ends_at });
        // The Cambion Drift follows Earth: day is Fass, night is Vome.
        let (state, next) = if day { ("Fass", "Vome") } else { ("Vome", "Fass") };
        out.push(Cycle { name: "Cambion Drift", state, next, ends_at });
    }

    // Orb Vallis: 1600 s loop, 400 s warm.
    let ms = now.timestamp_millis();
    let since = (ms - 1_541_837_628_000).rem_euclid(1_600_000);
    let (state, next, left_ms) = if since < 400_000 { ("Warm", "Cold", 400_000 - since) } else { ("Cold", "Warm", 1_600_000 - since) };
    let ends_at = Utc.timestamp_millis_opt(ms + left_ms).single().unwrap_or(now);
    out.push(Cycle { name: "Orb Vallis", state, next, ends_at });

    // Duviri: five moods of two hours each, in order, counted from the epoch.
    const MOODS: [&str; 5] = ["Sorrow", "Fear", "Joy", "Anger", "Envy"];
    const MOOD_MS: i64 = 7_200_000;
    let i = ms.div_euclid(MOOD_MS);
    out.push(Cycle {
        name: "Duviri",
        state: MOODS[i.rem_euclid(5) as usize],
        next: MOODS[(i + 1).rem_euclid(5) as usize],
        ends_at: Utc.timestamp_millis_opt((i + 1) * MOOD_MS).single().unwrap_or(now),
    });
    out
}

pub fn parse(raw: &Value, db: &ItemDb) -> WorldState {
    let now = Utc::now();
    let mut ws = WorldState { fetched_at: Some(now), ..Default::default() };

    for m in arr(raw, "ActiveMissions") {
        let modifier = s(m, "Modifier");
        let Some(tier) = game_tables::void_tier(modifier) else { continue };
        let expiry = date(m, "Expiry");
        if expiry.is_some_and(|e| e < now) {
            continue;
        }
        let node = s(m, "Node");
        ws.fissures.push(Fissure {
            tier: tier.into(),
            mission_type: game_tables::mission_type_label(s(m, "MissionType")),
            node: db.node_label(node),
            node_id: node.into(),
            steel_path: m.get("Hard").and_then(Value::as_bool).unwrap_or(false) || modifier.ends_with("Hard"),
            storm: false,
            expiry,
        });
    }
    for m in arr(raw, "VoidStorms") {
        let raw_tier = s(m, "ActiveMissionTier");
        let Some(tier) = game_tables::void_tier(raw_tier) else { continue };
        let expiry = date(m, "Expiry");
        if expiry.is_some_and(|e| e < now) {
            continue;
        }
        let node = s(m, "Node");
        ws.fissures.push(Fissure {
            tier: tier.into(),
            mission_type: db
                .regions
                .get(node)
                .map(|r| r.mission_type.clone())
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| "Railjack".into()),
            node: db.node_label(node),
            node_id: node.into(),
            steel_path: raw_tier.ends_with("Hard"),
            storm: true,
            expiry,
        });
    }
    ws.fissures.sort_by(|a, b| {
        (game_tables::void_tier_order(&a.tier), a.expiry).cmp(&(game_tables::void_tier_order(&b.tier), b.expiry))
    });

    if let Some(baro) = arr(raw, "VoidTraders").first() {
        ws.void_trader = Some(VoidTrader {
            location: game_tables::hub_label(s(baro, "Node")),
            activation: date(baro, "Activation"),
            expiry: date(baro, "Expiry"),
            inventory: arr(baro, "Manifest")
                .iter()
                .filter(|i| !s(i, "ItemType").contains("BaroTreasureBox"))
                .map(|i| {
                    let unique = store_item_path(s(i, "ItemType"));
                    BaroItem {
                        name: db.name(&unique),
                        ducats: i.get("PrimePrice").and_then(Value::as_u64).map(|n| n as u32),
                        credits: i.get("RegularPrice").and_then(Value::as_u64),
                        unique_name: unique,
                    }
                })
                .collect(),
        });
    }

    let sortie_from = |v: &Value, missions_key: &str| Sortie {
        id: v.get("_id").and_then(|i| i.get("$oid")).and_then(Value::as_str).unwrap_or_default().to_string(),
        boss: enum_tail(s(v, "Boss"), "SORTIE_BOSS_"),
        expiry: date(v, "Expiry"),
        missions: arr(v, missions_key)
            .iter()
            .map(|m| SortieMission {
                node: db.node_label(s(m, "node")),
                mission_type: game_tables::mission_type_label(s(m, "missionType")),
                modifier: {
                    let modifier = s(m, "modifierType");
                    if modifier.is_empty() { String::new() } else { enum_tail(modifier, "SORTIE_MODIFIER_") }
                },
            })
            .collect(),
    };
    ws.sortie = active(arr(raw, "Sorties"), now).map(|v| sortie_from(v, "Variants"));
    ws.archon_hunt = active(arr(raw, "LiteSorties"), now).map(|v| sortie_from(v, "Missions"));

    if let Some(season) = raw.get("SeasonInfo") {
        ws.nightwave = Some(Nightwave {
            season: season.get("Season").and_then(Value::as_i64).unwrap_or(0),
            expiry: date(season, "Expiry"),
            challenges: arr(season, "ActiveChallenges")
                .iter()
                .filter(|c| date(c, "Expiry").is_none_or(|e| e > now))
                .map(|c| {
                    let (title, kind, standing) = prettify_challenge(s(c, "Challenge"));
                    NightwaveChallenge { title, kind, standing, expiry: date(c, "Expiry") }
                })
                .collect(),
        });
    }

    for inv in arr(raw, "Invasions") {
        if inv.get("Completed").and_then(Value::as_bool).unwrap_or(false) {
            continue;
        }
        let goal = inv.get("Goal").and_then(Value::as_f64).unwrap_or(1.0).max(1.0);
        let count = inv.get("Count").and_then(Value::as_f64).unwrap_or(0.0);
        ws.invasions.push(Invasion {
            node: db.node_label(s(inv, "Node")),
            attacker: game_tables::faction_label(s(inv, "Faction")),
            defender: game_tables::faction_label(s(inv, "DefenderFaction")),
            attacker_reward: inv.get("AttackerReward").map(|r| reward(r, db)).unwrap_or_default(),
            defender_reward: inv.get("DefenderReward").map(|r| reward(r, db)).unwrap_or_default(),
            progress: ((count / goal + 1.0) / 2.0).clamp(0.0, 1.0),
        });
    }

    let mut cetus_expiry = None;
    for m in arr(raw, "SyndicateMissions") {
        let tag = s(m, "Tag");
        if tag == "CetusSyndicate" {
            cetus_expiry = date(m, "Expiry");
        }
        let jobs = arr(m, "Jobs");
        if jobs.is_empty() {
            continue;
        }
        let num = |j: &Value, k: &str| j.get(k).and_then(Value::as_u64).unwrap_or(0) as u32;
        ws.bounties.push(Bounty {
            tag: tag.to_string(),
            syndicate: game_tables::syndicate_label(tag),
            expiry: date(m, "Expiry"),
            jobs: jobs
                .iter()
                .map(|j| {
                    let vault = j.get("isVault").and_then(Value::as_bool).unwrap_or(false);
                    BountyJob {
                        job_type: s(j, "jobType").to_string(),
                        name: if vault { "Isolation Vault".into() } else { fallback_name(s(j, "jobType")) },
                        min_level: num(j, "minEnemyLevel"),
                        max_level: num(j, "maxEnemyLevel"),
                        mastery_req: num(j, "masteryReq"),
                        rotation: reward_rotation(s(j, "rewards")),
                        vault,
                    }
                })
                .collect(),
        });
    }

    ws.bounty_seed = active(arr(raw, "SyndicateMissions").iter().filter(|m| s(m, "Tag") == "HexSyndicate"), now)
        .and_then(|m| Some(BountySeed { seed: m.get("Seed")?.as_u64()?, expiry: date(m, "Expiry") }));

    for a in arr(raw, "Alerts") {
        let expiry = date(a, "Expiry");
        if expiry.is_some_and(|e| e < now) {
            continue;
        }
        let info = a.get("MissionInfo").unwrap_or(&Value::Null);
        let paid = info.get("missionReward").unwrap_or(&Value::Null);
        let item = arr(paid, "countedItems")
            .first()
            .map(|c| s(c, "ItemType").to_string())
            .or_else(|| arr(paid, "items").first().and_then(Value::as_str).map(store_item_path));
        let num = |k: &str| info.get(k).and_then(Value::as_u64).unwrap_or(0) as u32;
        ws.alerts.push(Alert {
            node: db.node_label(s(info, "location")),
            mission_type: game_tables::mission_type_label(s(info, "missionType")),
            faction: game_tables::faction_label(s(info, "faction")),
            min_level: num("minEnemyLevel"),
            max_level: num("maxEnemyLevel"),
            reward: reward(paid, db),
            reward_item: item,
            expiry,
        });
    }

    ws.cycles = cycles(now, cetus_expiry);
    ws.daily_reset = Some(next_daily_reset(now));
    ws.weekly_reset = Some(next_weekly_reset(now));
    ws.steel_path = Some(steel_path_honors(now));
    ws.ergo_glast = Some(ergo_glast_stock(now, db));
    ws.eleanor = Some(eleanor_stock(now, db));

    if let Some(c) = active(arr(raw, "EndlessXpSchedule"), now) {
        let pick = |cat: &str| -> Vec<String> {
            arr(c, "CategoryChoices")
                .iter()
                .find(|x| s(x, "Category") == cat)
                // Choices are code names: "AckAndBrunt" is the game's "Ack & Brunt".
                .map(|x| arr(x, "Choices").iter().filter_map(Value::as_str).map(|n| split_camel(n).replace(" And ", " & ")).collect())
                .unwrap_or_default()
        };
        ws.circuit = Some(Circuit { normal: pick("EXC_NORMAL"), steel_path: pick("EXC_HARD"), expiry: date(c, "Expiry") });
    }

    if let Some(d) = arr(raw, "DailyDeals").first() {
        let unique = store_item_path(s(d, "StoreItem"));
        let n = |k: &str| d.get(k).and_then(Value::as_u64).unwrap_or(0) as u32;
        ws.darvo = Some(DarvoDeal {
            name: db.name(&unique),
            original_price: n("OriginalPrice"),
            sale_price: n("SalePrice"),
            discount: n("Discount"),
            total: n("AmountTotal"),
            sold: n("AmountSold"),
            expiry: date(d, "Expiry"),
            unique_name: unique,
        });
    }

    if let Some(v) = arr(raw, "PrimeVaultTraders").first() {
        let manifest = arr(v, "Manifest");
        let featured = manifest
            .iter()
            .map(|i| (store_item_path(s(i, "ItemType")), i.get("PrimePrice").and_then(Value::as_u64).unwrap_or(0) as u32))
            .filter(|(u, _)| db.get(u).is_some_and(|info| info.kind.is_equipment()))
            .map(|(u, aya)| ResurgenceItem { name: db.name(&u), unique_name: u, aya })
            .collect();
        ws.prime_resurgence = Some(PrimeResurgence { expiry: date(v, "Expiry"), featured, total_offers: manifest.len() });
    }

    for c in arr(raw, "Conquests").iter().filter(|c| date(c, "Expiry").is_none_or(|e| e > now)) {
        let temporal = match s(c, "Type") {
            "CT_LAB" => false,
            "CT_HEX" => true,
            _ => continue,
        };
        let missions = arr(c, "Missions")
            .iter()
            .map(|m| {
                let hard = arr(m, "difficulties").iter().find(|d| s(d, "type") == "CD_HARD");
                ArchimedeaMission {
                    mission_type: game_tables::mission_type_label(s(m, "missionType")),
                    deviation: hard.map(|d| Modifier::from_tag(s(d, "deviation"))).unwrap_or_default(),
                    risks: hard.map(|d| arr(d, "risks").iter().filter_map(Value::as_str).map(Modifier::from_tag).collect()).unwrap_or_default(),
                }
            })
            .collect();
        let personal = arr(c, "Variables").iter().filter_map(Value::as_str).map(Modifier::from_tag).collect();
        ws.archimedea.push(Archimedea { temporal, missions, personal, expiry: date(c, "Expiry") });
    }
    ws.archimedea.sort_by_key(|a| a.temporal);

    if let Some(d) = active(arr(raw, "Descents"), now) {
        let mut floors: Vec<(u32, String, String)> = arr(d, "Challenges")
            .iter()
            .map(|c| (c.get("Index").and_then(Value::as_u64).unwrap_or(0) as u32, enum_tail(s(c, "Type"), "DT_"), s(c, "Challenge").to_string()))
            .collect();
        floors.sort_by_key(|f| f.0);
        ws.descendia = Some(Descendia { floors, expiry: date(d, "Expiry") });
    }

    if let Some(c) = active(arr(raw, "KnownCalendarSeasons"), now) {
        let rewards = arr(c, "Days")
            .iter()
            .filter_map(|d| {
                let choices: Vec<CalendarChoice> = arr(d, "events")
                    .iter()
                    .filter(|e| s(e, "type") == "CET_REWARD")
                    .map(|e| {
                        let unique = store_item_path(s(e, "reward"));
                        CalendarChoice { name: db.name(&unique), icon: db.image_url(&unique), unique_name: unique }
                    })
                    .collect();
                (!choices.is_empty()).then(|| CalendarReward { day: d.get("day").and_then(Value::as_u64).unwrap_or(0) as u32, choices })
            })
            .collect();
        ws.calendar = Some(Calendar { season: enum_tail(s(c, "Season"), "CST_"), rewards, expiry: date(c, "Expiry") });
    }
        ws
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_ends_are_stable() {
        // Two checks a minute apart (with sub-second noise) see the same end times.
        let t = Utc.with_ymd_and_hms(2026, 11, 27, 0, 33, 0).unwrap() + Duration::nanoseconds(123_456_789);
        let a = cycles(t, None);
        let b = cycles(t + Duration::seconds(61) + Duration::nanoseconds(7), None);
        for (a, b) in a.iter().zip(&b) {
            assert_eq!((a.name, a.ends_at), (b.name, b.ends_at));
        }
    }

    #[test]
    fn duviri_moods_follow_the_clock() {
        // 2026-11-27 00:00 UTC was the start of an Anger mood (checked against warframestat).
        let t = Utc.with_ymd_and_hms(2026, 11, 27, 1, 0, 0).unwrap();
        let duviri = |t| cycles(t, None).into_iter().find(|c| c.name == "Duviri").unwrap();
        let c = duviri(t);
        assert_eq!((c.state, c.next, c.ends_at), ("Anger", "Envy", Utc.with_ymd_and_hms(2026, 11, 27, 2, 0, 0).unwrap()));
        assert_eq!(duviri(t + Duration::hours(2)).state, "Envy");
        assert_eq!(duviri(t + Duration::hours(4)).state, "Sorrow");
    }

    #[test]
    fn bounty_rotation_from_reward_table() {
        let r = reward_rotation;
        assert_eq!(r("/Lotus/Types/Game/MissionDecks/EidolonJobMissionRewards/TierATableCRewards"), Some('C'));
        assert_eq!(r("/Lotus/Types/Game/MissionDecks/DeimosMissionRewards/VaultBountyTierBTableBRewards"), Some('B'));
        assert_eq!(r("/Lotus/Types/Game/MissionDecks/EidolonJobMissionRewards/NarmerTableCRewards"), Some('C'));
        assert_eq!(r(""), None);
    }

    #[test]
    fn cycles_are_in_future() {
        let now = Utc::now();
        for c in cycles(now, Some(now + Duration::minutes(30))) {
            assert!(c.ends_at > now, "{} ends in the past", c.name);
        }
    }

    #[test]
    fn earth_night_is_last_50_minutes() {
        let now = Utc::now();
        let c = cycles(now, Some(now + Duration::minutes(30)));
        let earth = c.iter().find(|c| c.name == "Earth").unwrap();
        assert_eq!(earth.state, "Night");
    }

    #[test]
    fn parses_minimal_world_state() {
        let now_ms = Utc::now().timestamp_millis();
        let raw = serde_json::json!({
            "ActiveMissions": [{ "Node": "SolNode1", "MissionType": "MT_SURVIVAL", "Modifier": "VoidT2",
                "Expiry": {"$date": {"$numberLong": (now_ms + 600_000).to_string()}} }],
            "VoidTraders": [{ "Node": "EarthHUB", "Activation": {"$date": {"$numberLong": "1"}},
                "Expiry": {"$date": {"$numberLong": (now_ms + 1000).to_string()}}, "Manifest": [] }]
        });
        let ws = parse(&raw, &ItemDb::default());
        assert_eq!(ws.fissures.len(), 1);
        assert_eq!(ws.fissures[0].tier, "Meso");
        assert!(ws.void_trader.unwrap().is_active(Utc::now()));
    }

    #[test]
    fn bounty_seed_is_the_running_rotations() {
        let now_ms = Utc::now().timestamp_millis();
        let at = |ms: i64| serde_json::json!({ "$date": { "$numberLong": (now_ms + ms).to_string() } });
        let rotation = |tag: &str, seed: u64, from: i64, to: i64| serde_json::json!({ "Tag": tag, "Seed": seed, "Activation": at(from), "Expiry": at(to) });
        let raw = serde_json::json!({ "SyndicateMissions": [
            rotation("CetusSyndicate", 1, -1000, 60_000),
            rotation("HexSyndicate", 2, -60_000, -1000),
            rotation("HexSyndicate", 3, -1000, 60_000),
        ] });
        let seed = parse(&raw, &ItemDb::default()).bounty_seed.unwrap();
        assert_eq!((seed.seed, seed.expiry.map(|e| e.timestamp_millis())), (3, Some(now_ms + 60_000)));
    }

    #[test]
    fn parses_weekly_content() {
        let far = serde_json::json!({"$date": {"$numberLong": "4102444800000"}});
        let raw = serde_json::json!({
            "Sorties": [{ "_id": {"$oid": "s1"}, "Boss": "SORTIE_BOSS_KELA", "Expiry": far, "Variants": [] }],
            "Conquests": [
                { "Type": "CT_HEX", "Expiry": far, "Variables": ["TimeDilation"], "Missions": [{ "missionType": "MT_SURVIVAL",
                    "difficulties": [{ "type": "CD_NORMAL", "deviation": "A", "risks": [] }, { "type": "CD_HARD", "deviation": "GestatingTumors", "risks": ["HostileOvergrowth", "EfervonFog"] }] }] },
                { "Type": "CT_LAB", "Expiry": far, "Variables": [], "Missions": [] }
            ],
            "Descents": [{ "Expiry": far, "Challenges": [{ "Index": 2, "Type": "DT_LOOT_CREATURES", "Challenge": "BasicLootCreatures" }, { "Index": 1, "Type": "DT_SHRINE_DEFENSE", "Challenge": "NC_Darkness" }] }],
            "KnownCalendarSeasons": [{ "Season": "CST_SUMMER", "Expiry": far, "Days": [
                { "day": 185, "events": [{ "type": "CET_CHALLENGE", "challenge": "x" }] },
                { "day": 189, "events": [{ "type": "CET_REWARD", "reward": "/Lotus/StoreItems/Types/Recipes/Components/FormaBlueprint" }, { "type": "CET_REWARD", "reward": "/Lotus/StoreItems/Types/Items/MiscItems/Kuva" }] }
            ] }]
        });
        let ws = parse(&raw, &ItemDb::default());
        assert_eq!(ws.sortie.unwrap().id, "s1");
        assert_eq!(ws.archimedea.iter().map(|a| a.temporal).collect::<Vec<_>>(), [false, true]);
        let eta = &ws.archimedea[1];
        assert_eq!((eta.missions[0].deviation.name.as_str(), eta.missions[0].risks.len(), eta.personal[0].name.as_str()), ("Gestating Tumors", 2, "Time Dilation"));
        let floors = ws.descendia.unwrap().floors;
        assert_eq!((floors[0].0, floors[0].1.as_str(), floors[0].2.as_str()), (1, "Shrine Defense", "NC_Darkness"));
        let cal = ws.calendar.unwrap();
        assert_eq!((cal.season.as_str(), cal.rewards.len(), cal.rewards[0].day), ("Summer", 1, 189));
        assert_eq!(cal.rewards[0].choices[1].unique_name, "/Lotus/Types/Items/MiscItems/Kuva");
    }

    #[test]
    fn circuit_choices_use_game_names() {
        let far = serde_json::json!({"$date": {"$numberLong": "4102444800000"}});
        let raw = serde_json::json!({ "EndlessXpSchedule": [{ "Activation": {"$date": {"$numberLong": "1"}}, "Expiry": far, "CategoryChoices": [
            { "Category": "EXC_NORMAL", "Choices": ["Loki", "Mag", "Rhino"] },
            { "Category": "EXC_HARD", "Choices": ["AckAndBrunt", "Soma", "Vasto", "NamiSolo", "Burston"] }
        ] }] });
        let c = parse(&raw, &ItemDb::default()).circuit.unwrap();
        assert_eq!(c.steel_path, ["Ack & Brunt", "Soma", "Vasto", "Nami Solo", "Burston"]);
        // This week (2026-12-07) in the fixed table, so later weeks stay browsable.
        let week = super::super::weekly::circuit_week(Utc.with_ymd_and_hms(2026, 12, 9, 12, 0, 0).unwrap(), 0);
        assert!(super::super::weekly::circuit_matches(&week, &c.normal, &c.steel_path));
    }

    #[test]
    fn vendor_rotations_follow_the_wiki_grids() {
        let db = ItemDb::default();
        // 2025-03-18 opened Batch A; four days later Batch B; eight days later A again.
        let start = Utc.with_ymd_and_hms(2025, 3, 18, 0, 0, 0).unwrap();
        let e = eleanor_stock(start, &db);
        assert_eq!((e.batch, e.items[0].name, e.rotates_at), (Some('A'), "Coda Hema", start + Duration::days(4)));
        assert_eq!(eleanor_stock(start + Duration::days(4), &db).batch, Some('B'));
        assert_eq!(eleanor_stock(start - Duration::seconds(1), &db).batch, Some('B'));
        assert_eq!(eleanor_stock(start + Duration::days(8), &db).batch, Some('A'));
        // Ergo Glast's grid runs a day ahead of Eleanor's: 2015-12-03 + 4n lands on 2025-03-17.
        let g = ergo_glast_stock(start, &db);
        assert_eq!((g.items.len(), g.rotates_at), (5, Utc.with_ymd_and_hms(2025, 3, 21, 0, 0, 0).unwrap()));
    }

    #[test]
    fn steel_path_rotation() {
        // 2020-11-16 starts the rotation at index 0; one week later is index 1.
        let start = Utc.with_ymd_and_hms(2020, 11, 16, 12, 0, 0).unwrap();
        assert_eq!(steel_path_honors(start).reward, "Umbra Forma Blueprint");
        assert_eq!(steel_path_honors(start + Duration::days(7)).reward, "50,000 Kuva");
        assert_eq!(steel_path_honors(start + Duration::days(56)).reward, "Umbra Forma Blueprint");
        use chrono::Datelike;
        assert_eq!(next_weekly_reset(start).weekday(), chrono::Weekday::Mon);
    }

    #[test]
    fn challenge_names() {
        let (t, k, st) = prettify_challenge("/Lotus/Types/Challenges/Seasons/Weekly/SeasonWeeklyHardKillEnemies");
        assert_eq!((t.as_str(), k, st), ("Kill Enemies", "Elite Weekly", 7000));
    }
}
