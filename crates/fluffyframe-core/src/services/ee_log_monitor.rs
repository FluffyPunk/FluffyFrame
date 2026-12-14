//! EE.log tail (original: `services/eeLogMonitor.ts`, `tradeLogSanitize.ts`).
//!
//! Polls the log, follows truncation on game restart, and emits logins, whispers,
//! completed trades, mission ends, riven cycles and the relic reward screen.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use crossbeam_channel::{Receiver, Sender, unbounded};
use serde::{Deserialize, Serialize};

use super::ee_log_path;
use super::server_log::ServerLog;
use crate::config::constants::EE_LOG_POLL;

const MAX_READ_BYTES: u64 = 256 * 1024;
const CHAT_TAB_MARKER: &str = "ChatRedux::AddTab: Adding tab with channel name: ";
const TRADE_SUCCESS: &str = "The trade was successful!";
const OFFERING: &str = "You are offering:";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TradeKind {
    Sale,
    Purchase,
    Trade,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Given,
    Received,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TradeItem {
    pub name: String,
    pub count: u32,
    pub direction: Direction,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogTrade {
    pub partner: String,
    pub kind: TradeKind,
    pub platinum: u32,
    pub items: Vec<TradeItem>,
}

#[derive(Debug, Clone)]
pub enum LogEvent {
    /// The file the monitor follows (or `None` when not found).
    Attached(Option<PathBuf>),
    /// The log was recreated: the game (re)started.
    GameStarted,
    LoginComplete,
    /// The account's in-game name ("Logged in <name>").
    PlayerName(String),
    Whisper(String),
    TradeCompleted(LogTrade),
    MissionEnded,
    /// The game reloaded the inventory from DE's servers (`OnInventoryResults`):
    /// at login and after missions, the hub and other changes.
    InventorySynced,
    /// A market purchase went through (the purchase celebration screen).
    PurchaseCompleted,
    /// A riven cycle was sent to DE's servers: its new roll is pending in
    /// the inventory.
    RivenCycled,
    /// The roll to keep after a cycle was chosen and sent: nothing is pending.
    RivenChosen,
    /// A cycle or the choice after one was sent, but the log cut the question
    /// that tells which (long translated text, from Proton's log).
    RivenSent,
    /// A void relic was loaded for the squad (its unique name, refinement
    /// included): each player's relic loads after they join.
    RelicLoaded(String),
    /// The relic reward screen shows its cards.
    RelicRewardsShown(RelicRewards),
    /// The relic reward screen closed.
    RelicRewardsClosed,
    /// The game's language (`en`, `de`, `ru`…), which its item names are in.
    GameLanguage(String),
    /// An arbitration's level connected (log time; see [`super::arbi_run`]),
    /// and its tileset's folder.
    ArbitrationStarted { at: f64, node: String, name: Option<String>, tileset: Option<String> },
    /// A step of the arbitration being played (log time).
    Arbi(f64, super::arbi_run::ArbiStep),
    /// A step of an Eidolon hunt (log time; see [`super::eidolon_run`]).
    Eidolon(f64, super::eidolon_run::EidolonEvent),
    /// A step of a Profit-Taker fight (log time; see [`super::pt_run`]).
    ProfitTaker(f64, super::pt_run::PtEvent),
    /// The arbitration ended (log time): `completed` when the mission ended
    /// on its own (extraction), not when the player aborted it.
    ArbitrationEnded { at: f64, completed: bool },
}

/// What the log tells about a relic reward screen. The other players' cards
/// are only on screen; the log has their relics.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RelicRewards {
    /// Rewards the log names (unique names), the player's own first. A client
    /// only learns its own; the rest come from the screen.
    pub known: Vec<String>,
    /// Cards on the screen: one per player with a reward.
    pub players: usize,
    /// The squad's relics, as loaded since the squad formed.
    pub relics: Vec<String>,
}

/// A squad member joining (`AddSquadMember: <name>, mm=…, squadCount=<n>`);
/// a count of 1 is the player alone, so a new squad.
const SQUAD_MEMBER: &str = "AddSquadMember: ";
/// A relic in play loading (`Resource load completed 0x… (/Lotus/Types/Game/
/// Projections/…) in …`). Browsing relics loads their `/Lotus/StoreItems/…`
/// entry instead, which doesn't match.
const RESOURCE_LOADED: &str = "Resource load completed ";
const RELIC_PATH: &str = "(/Lotus/Types/Game/Projections/";
/// The reward screen asks for the rewards…
const REWARDS_REQUESTED: &str = "VoidProjections: GetVoidProjectionRewards";
/// …gets the player's own (`VoidProjections: <account> gets reward /Lotus/StoreItems/…`)…
const GETS_REWARD: &str = " gets reward ";
/// …hears from each player (`VoidProjections: Host|Client got reward info from <account>`)…
const REWARD_INFO_FROM: &str = "got reward info from ";
/// …and shows the cards.
const REWARDS_SHOWN: &str = "ProjectionRewardChoice.lua: Got rewards";
const REWARDS_CLOSED: [&str; 2] =
    ["ProjectionRewardChoice.lua: Relic reward screen shut down", "VoidProjections: CloseVoidProjectionRewardScreen"];

/// The mission the squad picked (`Net [Info]: Set squad mission: {"difficulty":1,"name":"ClanNode21_EliteAlert"}`;
/// empty when cleared). Arbitrations are the nodes' `_EliteAlert` missions.
const SQUAD_MISSION: &str = "Set squad mission: ";
const ARBITRATION_SUFFIX: &str = "_EliteAlert";
/// Its name as the game shows it (`Mission name: Kelashin (Neptune) - Arbitration`).
const MISSION_NAME: &str = "ThemedSquadOverlay.lua: Mission name: ";
/// A level (mission, hub or ship) finished loading: the picked mission starts.
const LEVEL_CONNECTED: &str = "Game successfully connected to: ";

/// A mission's end screen (any mission, completed or aborted)…
const MISSION_END: &str = "Sys [Info]: EOM missionLocationUnlocked=";
/// …which an abort precedes (`TopMenu.lua: Abort: host/no session`).
const MISSION_ABORT: &str = "TopMenu.lua: Abort:";

/// The riven cycle screen opening.
const REROLL_SCREEN: &str = "Created /Lotus/Interface/OmegaRerollSelection.swf";
/// The "please wait" dialog the game shows while a request is with DE's
/// servers (the key, not its translation).
const SERVER_WAIT: &str = "NavBar_QuickMatchPleaseWait";
/// A wait this long after the cycle screen opened can be its request: the
/// log doesn't say when the screen closes.
const REROLL_SESSION_SECS: f64 = 15.0 * 60.0;
/// A dialog answered "Yes" (`Dialog::SendResult(4)`; "No" is 5).
const DIALOG_YES: &str = "Dialog::SendResult(4)";
const DIALOG_OPENED: &str = "Dialog::CreateOkCancel(description=";
/// The wait follows the "Yes" that sent the request within this (0.125s in logs).
const YES_TO_WAIT_SECS: f64 = 1.0;

/// Whether a confirm dialog's question shows a number. The cycle confirm
/// names its Kuva cost ("…cycle Caustacyst Acriata for 3,500?"); choosing the
/// roll ("Cycle Riven into current selection?") doesn't. The wording is
/// translated, the digits aren't.
fn dialog_has_number(line: &str) -> bool {
    let Some(start) = line.find(DIALOG_OPENED) else { return false };
    let rest = &line[start + DIALOG_OPENED.len()..];
    let question = rest.find("title=").map_or(rest, |end| &rest[..end]);
    question.chars().any(|c| c.is_ascii_digit())
}

/// The seconds-since-start stamp a log line begins with ("42.894 Sys …").
fn line_time(line: &str) -> Option<f64> {
    line.split_whitespace().next()?.parse().ok()
}

/// Strips platform glyphs (PUA code points, U+FFFD and trailing non-ASCII).
pub fn strip_platform_glyphs(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .filter(|&c| !(('\u{E000}'..='\u{F8FF}').contains(&c) || c == '\u{FFFD}'))
        .collect();
    let trimmed = cleaned.trim_end_matches(|c: char| !c.is_ascii());
    trimmed.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A log framework line rather than an item ("11828.904 Script [Info]: Dialog.lua: …").
pub fn is_log_framework_line(value: &str) -> bool {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"^\d+\.\d+\s|\[(Info|Error|Warning)\]|\b[A-Za-z_]+\.lua\b").unwrap())
        .is_match(value)
}

/// Cuts the `Dialog::CreateOkCancel` arg tail glued to the last item.
pub fn strip_dialog_arg_tail(value: &str) -> String {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"(?i),?\s*\b(?:title|leftItem|rightItem)=.*$").unwrap())
        .replace(value, "")
        .into_owned()
}

fn has_dialog_tail(value: &str) -> bool {
    value.contains("leftItem=") || value.contains("rightItem=")
}

/// Private chat tabs prefix the username with `F`.
pub fn parse_whisper_username(line: &str) -> Option<String> {
    let start = line.find(CHAT_TAB_MARKER)? + CHAT_TAB_MARKER.len();
    let rest = &line[start..];
    let name = &rest[..rest.find(" to index")?];
    let name = name.strip_prefix('F')?;
    let name = name.trim_end_matches(|c: char| !c.is_ascii()).trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// Parses the buffered trade confirmation dialog.
pub fn parse_trade_dialog(lines: &[String]) -> Option<LogTrade> {
    let text = lines.join("\n");
    let desc = &text[text.find(OFFERING)?..];
    let re = regex::Regex::new(r"(?is)and will receive from\s+(.+?)\s+the following:").unwrap();
    let m = re.captures(desc)?;
    let divider = m.get(0)?;
    let partner = strip_platform_glyphs(m.get(1)?.as_str());
    let offering = &desc[OFFERING.len()..divider.start()];
    let receiving = &desc[divider.end()..];

    let plat_re = regex::Regex::new(r"(?i)^Platinum(?:\s+x\s+(\d+))?$").unwrap();
    let stack_re = regex::Regex::new(r"(?i)^(.+?)\s+x\s+(\d+)$").unwrap();
    let parse_block = |block: &str, direction: Direction| -> (Vec<TradeItem>, u32) {
        let mut plat = 0;
        let mut items: Vec<TradeItem> = Vec::new();
        for raw in block.split(['\n', '\r']) {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with("leftItem=") || line.starts_with("rightItem=") || line.starts_with("title=") {
                break;
            }
            let without_tail = strip_dialog_arg_tail(line);
            if is_log_framework_line(&without_tail) {
                continue;
            }
            let cleaned = strip_platform_glyphs(&without_tail);
            if cleaned.is_empty() {
                continue;
            }
            if let Some(c) = plat_re.captures(&cleaned) {
                plat += c.get(1).and_then(|n| n.as_str().parse().ok()).unwrap_or(1);
                continue;
            }
            let (name, qty) = match stack_re.captures(&cleaned) {
                Some(c) => (c[1].trim().to_string(), c[2].parse().unwrap_or(1)),
                None => (cleaned.clone(), 1),
            };
            match items.iter_mut().find(|i| i.name == name) {
                Some(existing) => existing.count += qty,
                None => items.push(TradeItem { name, count: qty, direction }),
            }
        }
        (items, plat)
    };
    let (mut given, spent) = parse_block(offering, Direction::Given);
    let (received, gained) = parse_block(receiving, Direction::Received);
    let kind = match (gained > 0, spent > 0) {
        (true, false) => TradeKind::Sale,
        (false, true) => TradeKind::Purchase,
        _ => TradeKind::Trade,
    };
    given.extend(received);
    Some(LogTrade { partner, kind, platinum: gained.max(spent), items: given })
}

/// Line-level state machine, separate from file IO so it is testable.
fn is_login_line(line: &str) -> bool {
    line.contains("MainMenu::LoginDone result=true") || line.contains("Logging in as ")
}

/// "Sys [Info]: Logged in <name>" → the name, without platform glyphs.
fn player_name(line: &str) -> Option<String> {
    let name = strip_platform_glyphs(line.split_once("Sys [Info]: Logged in ")?.1.trim());
    Some(name).filter(|n| !n.is_empty() && !n.contains(' '))
}

/// "Sys [Info]: Using language: _de" (near the log's top) → "de".
fn game_language(line: &str) -> Option<String> {
    let code = line.split_once("Using language: ")?.1.trim().trim_start_matches('_');
    (!code.is_empty() && !code.contains(' ')).then(|| code.to_lowercase())
}

/// What the log already shows when following starts.
#[derive(Debug, Default, PartialEq)]
struct CaughtUp {
    logged_in: bool,
    name: Option<String>,
    language: Option<String>,
}

/// The login state, player name and game language the log already shows:
/// following starts at the end of the file, so a game started before the app
/// would otherwise look logged out (and nameless) until its next restart.
fn catch_up(path: &std::path::Path) -> CaughtUp {
    use std::io::BufRead;
    let Ok(file) = std::fs::File::open(path) else { return CaughtUp::default() };
    let mut reader = std::io::BufReader::new(file);
    let mut seen = CaughtUp::default();
    let mut line = Vec::new();
    while reader.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
        let text = String::from_utf8_lossy(&line);
        seen.logged_in |= is_login_line(&text);
        seen.name = player_name(&text).or(seen.name);
        seen.language = game_language(&text).or(seen.language);
        line.clear();
    }
    seen
}

#[derive(Default)]
pub struct LineParser {
    dialog: Vec<String>,
    dialog_open: bool,
    dialog_sealed: bool,
    last_dialog: Option<Vec<String>>,
    /// The live log cut the last trade dialog short: its items come only
    /// with EE.log's whole copy, read seconds later.
    trade_dialog_cut: bool,
    /// The trade went through before that copy came: it's recorded when the
    /// dialog does (EE.log's copy of the success line is skipped as seen).
    trade_awaits_dialog: bool,
    /// When the riven cycle screen last opened (log time).
    reroll_screen_at: Option<f64>,
    /// Whether the last confirm dialog showed a number (a cycle's cost);
    /// `None` when its question was cut short.
    dialog_numbered: Option<bool>,
    /// The last "Yes": when, and whether its dialog showed a number.
    yes: Option<(f64, Option<bool>)>,
    /// When the newest confirm dialog opened (log time): EE.log's late copy
    /// of an older one, cut short live, mustn't count as the latest.
    dialog_at: f64,
    /// Relics loaded since the squad formed.
    squad_relics: Vec<String>,
    /// The reward screen being filled in: rewards named, players heard from.
    rewards: Option<(Vec<String>, HashSet<String>)>,
    /// Whether the reward screen's cards are showing.
    rewards_shown: bool,
    /// The squad's picked mission and its shown name, until its level loads.
    squad_mission: Option<String>,
    mission_name: Option<String>,
    /// An arbitration's level is loaded: its drones count.
    in_arbitration: bool,
    pt: super::pt_run::PtLines,
    /// The newest line's log time: one well before it starts another game
    /// session (a restart, or another EE.log picked in settings).
    last_at: f64,
}

/// How far a line's time may fall behind the newest one in the same session:
/// EE.log's lines come up to ~10 s after the live output's.
const SESSION_CLOCK_SLACK: f64 = 120.0;

impl LineParser {
    /// An arbitration starting and its drones.
    fn arbitration(&mut self, line: &str, out: &mut Vec<LogEvent>) {
        if let Some((_, json)) = line.split_once(SQUAD_MISSION) {
            self.squad_mission = serde_json::from_str::<serde_json::Value>(json.trim())
                .ok()
                .and_then(|v| v.get("name")?.as_str().map(str::to_string));
        } else if let Some((_, name)) = line.split_once(MISSION_NAME) {
            self.mission_name = Some(name.trim().to_string());
        } else if line.contains(LEVEL_CONNECTED) {
            let node = self.squad_mission.as_deref().and_then(|m| m.strip_suffix(ARBITRATION_SUFFIX));
            self.in_arbitration = node.is_some();
            if let (Some(node), Some(at)) = (node, line_time(line)) {
                // `…/Infestation/InfestedCorpusShipSurvival/VIZ.lp ]===`: the level's folder.
                let tileset = line.split_whitespace().find(|w| w.starts_with("/Lotus/Levels/")).and_then(|path| {
                    let mut parts = path.rsplit('/');
                    parts.next();
                    parts.next().filter(|p| !p.is_empty()).map(str::to_string)
                });
                out.push(LogEvent::ArbitrationStarted { at, node: node.to_string(), name: self.mission_name.take(), tileset });
            }
        } else if line.contains(MISSION_END) || line.contains(MISSION_ABORT) {
            // An abort logs its line, then the mission's end: the first one
            // seen tells how the run ended.
            if std::mem::take(&mut self.in_arbitration)
                && let Some(at) = line_time(line)
            {
                out.push(LogEvent::ArbitrationEnded { at, completed: line.contains(MISSION_END) });
            }
        } else if self.in_arbitration
            && let Some(at) = line_time(line)
            && let Some(step) = super::arbi_run::step(line)
        {
            out.push(LogEvent::Arbi(at, step));
        }
    }

    /// The relic reward screen and the squad's relics.
    fn relic_rewards(&mut self, line: &str, out: &mut Vec<LogEvent>) {
        if let Some((_, member)) = line.split_once(SQUAD_MEMBER) {
            if member.rsplit_once("squadCount=").is_some_and(|(_, n)| n.trim() == "1") {
                self.squad_relics.clear();
            }
        } else if line.contains(RESOURCE_LOADED)
            && let Some(start) = line.find(RELIC_PATH)
            && let Some((relic, _)) = line[start + 1..].split_once(')')
        {
            if !self.squad_relics.iter().any(|r| r == relic) {
                self.squad_relics.push(relic.to_string());
                out.push(LogEvent::RelicLoaded(relic.to_string()));
            }
        } else if line.contains(REWARDS_REQUESTED) {
            self.rewards = Some(Default::default());
        } else if line.contains("VoidProjections: ")
            && let Some((_, reward)) = line.split_once(GETS_REWARD)
        {
            let reward = super::item_database::store_item_path(reward.trim());
            self.rewards.get_or_insert_default().0.push(reward);
        } else if let Some((_, player)) = line.split_once(REWARD_INFO_FROM) {
            self.rewards.get_or_insert_default().1.insert(player.trim().to_string());
        } else if line.contains(REWARDS_SHOWN) {
            let (known, players) = self.rewards.take().unwrap_or_default();
            let players = players.len().max(known.len()).max(1);
            out.push(LogEvent::RelicRewardsShown(RelicRewards { known, players, relics: self.squad_relics.clone() }));
            self.rewards_shown = true;
        } else if REWARDS_CLOSED.iter().any(|c| line.contains(c)) && std::mem::take(&mut self.rewards_shown) {
            out.push(LogEvent::RelicRewardsClosed);
        }
    }

    /// A line only the start of which came through (Proton's log cuts long
    /// ones): a confirm dialog's question is then unknown.
    pub fn cut(&mut self, start: &str) {
        if start.contains(DIALOG_OPENED) && !start.contains(SERVER_WAIT) {
            self.dialog_numbered = None;
            self.dialog_at = line_time(start).unwrap_or(self.dialog_at);
        }
        if start.contains(OFFERING) {
            // An older dialog (one declined) mustn't stand in for this one.
            self.dialog.clear();
            self.dialog_open = false;
            self.last_dialog = None;
            self.trade_dialog_cut = true;
        }
    }

    pub fn handle(&mut self, line: &str, out: &mut Vec<LogEvent>) {
        // Log time counts from the game's start: a clock gone back is a new
        // session, and an open arbitration, reroll or dialog of the old one
        // would otherwise run on against it.
        if let Some(at) = line_time(line) {
            if at + SESSION_CLOCK_SLACK < self.last_at {
                *self = Self::default();
            }
            self.last_at = self.last_at.max(at);
        }
        self.relic_rewards(line, out);
        self.arbitration(line, out);
        let mission_ended = line.contains(MISSION_END) || line.contains(MISSION_ABORT);
        if let Some(ev) = self.pt.parse(line, mission_ended)
            && let Some(at) = line_time(line)
        {
            out.push(LogEvent::ProfitTaker(at, ev));
        }
        if let Some(ev) = super::eidolon_run::parse_line(line)
            && let Some(at) = line_time(line)
        {
            out.push(LogEvent::Eidolon(at, ev));
        }
        if is_login_line(line) {
            out.push(LogEvent::LoginComplete);
        }
        if let Some(name) = player_name(line) {
            out.push(LogEvent::PlayerName(name));
        }
        if let Some(language) = game_language(line) {
            out.push(LogEvent::GameLanguage(language));
        }
        if let Some(name) = parse_whisper_username(line) {
            out.push(LogEvent::Whisper(name));
        }
        if mission_ended {
            out.push(LogEvent::MissionEnded);
        }
        if line.contains("Sys [Info]: OnInventoryResults completed") {
            out.push(LogEvent::InventorySynced);
        }
        if line.contains("Created /Lotus/Interface/PurchaseCelebration.swf") {
            out.push(LogEvent::PurchaseCompleted);
        }
        if line.contains(REROLL_SCREEN) {
            self.reroll_screen_at = line_time(line);
            // The log's clock restarts with the game: dialogs count from here.
            self.dialog_at = self.reroll_screen_at.unwrap_or(0.0);
        }
        if line.contains(SERVER_WAIT) {
            // A request sent by a "Yes" on the cycle screen: a cycle when its
            // dialog showed the cost, else the choice of roll.
            if let (Some(opened), Some(now), Some((yes_at, cycle))) = (self.reroll_screen_at, line_time(line), self.yes.take())
                && (0.0..REROLL_SESSION_SECS).contains(&(now - opened))
                && (0.0..YES_TO_WAIT_SECS).contains(&(now - yes_at))
            {
                out.push(match cycle {
                    Some(true) => LogEvent::RivenCycled,
                    Some(false) => LogEvent::RivenChosen,
                    None => LogEvent::RivenSent,
                });
            }
        } else if line.contains(DIALOG_OPENED) {
            let at = line_time(line).unwrap_or(f64::MAX);
            if at >= self.dialog_at {
                self.dialog_numbered = Some(dialog_has_number(line));
                self.dialog_at = at;
            }
        }
        if line.contains(DIALOG_YES) {
            self.yes = line_time(line).map(|t| (t, self.dialog_numbered));
        }
        if line.contains(TRADE_SUCCESS) {
            let lines = if self.dialog_open { Some(std::mem::take(&mut self.dialog)) } else { self.last_dialog.take() };
            self.dialog_open = false;
            match lines {
                Some(lines) => self.trade_completed(&lines, out),
                None => self.trade_awaits_dialog = std::mem::take(&mut self.trade_dialog_cut),
            }
            return;
        }
        if line.contains(OFFERING) {
            self.trade_dialog_cut = false;
            self.dialog = vec![line.to_string()];
            self.dialog_open = true;
            self.dialog_sealed = has_dialog_tail(line);
            if self.dialog_sealed {
                self.dialog_complete(out);
            }
            return;
        }
        if self.dialog_open && !self.dialog_sealed {
            for (i, segment) in line.split('\r').enumerate() {
                if is_log_framework_line(&strip_dialog_arg_tail(segment)) {
                    if i == 0 {
                        self.dialog_sealed = true;
                    }
                    break;
                }
                if !segment.trim().is_empty() {
                    self.dialog.push(segment.to_string());
                }
                if has_dialog_tail(segment) {
                    self.dialog_sealed = true;
                    break;
                }
            }
            if self.dialog_sealed {
                self.dialog_complete(out);
            }
        }
    }

    /// A trade dialog read to its end: kept for the success line, or the
    /// trade a success already confirmed.
    fn dialog_complete(&mut self, out: &mut Vec<LogEvent>) {
        let lines = std::mem::take(&mut self.dialog);
        self.dialog_open = false;
        if std::mem::take(&mut self.trade_awaits_dialog) {
            self.trade_completed(&lines, out);
        } else {
            self.last_dialog = Some(lines);
        }
    }

    fn trade_completed(&mut self, lines: &[String], out: &mut Vec<LogEvent>) {
        self.trade_dialog_cut = false;
        if let Some(trade) = parse_trade_dialog(lines) {
            out.push(LogEvent::TradeCompleted(trade));
        }
    }
}

/// Lines already handled from the game's live debug output (Windows' debug
/// channel, or Proton's log on Linux), so EE.log's copy of them, written
/// seconds later, is skipped. Lines the live source missed (before it
/// started, cut short, or with no Proton log) still come from EE.log.
/// Counted, for lines that repeat word for word.
#[derive(Default)]
struct Seen {
    counts: HashMap<String, u32>,
    order: VecDeque<String>,
}

impl Seen {
    /// Lines remembered at most: well over what EE.log lags behind by.
    const MAX: usize = 20_000;

    fn add(&mut self, line: &str) {
        *self.counts.entry(line.to_string()).or_default() += 1;
        self.order.push_back(line.to_string());
        while self.order.len() > Self::MAX {
            let old = self.order.pop_front().expect("longer than MAX");
            self.forget(&old);
        }
    }

    /// Whether `line` was seen already (and counts it off). Its entry in
    /// `order` just ages out; forgetting a line no longer counted is a no-op.
    fn take(&mut self, line: &str) -> bool {
        let seen = self.counts.contains_key(line);
        self.forget(line);
        seen
    }

    fn forget(&mut self, line: &str) {
        if let Some(n) = self.counts.get_mut(line) {
            *n -= 1;
            if *n == 0 {
                self.counts.remove(line);
            }
        }
    }
}

pub struct MonitorHandle {
    paths: Sender<Option<String>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl MonitorHandle {
    /// Switch the file without losing an open reroll, the live cursor or pending duplicates
    /// (a file from another game session still resets the parser: see [`LineParser::handle`]).
    pub fn set_path(&self, path: Option<String>) {
        let _ = self.paths.send(path);
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Starts following EE.log. History is skipped: only lines written from now on count.
/// `live_server`: the wf-api server to follow the game's live log from
/// (`<host>:<port>`), if any; asked again every ~10 s, so a settings change
/// applies without a restart.
pub fn spawn(override_path: Option<String>, live_server: impl Fn() -> Option<String> + Send + 'static, tx: Sender<LogEvent>) -> MonitorHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = stop.clone();
    let (paths, changes) = unbounded();
    let thread = std::thread::Builder::new()
        .name("ee-log".into())
        .spawn(move || run(override_path, changes, &live_server, tx, stop_flag))
        .expect("spawn ee-log thread");
    MonitorHandle { paths, stop, thread: Some(thread) }
}

fn run(mut override_path: Option<String>, changes: Receiver<Option<String>>, live_server: &dyn Fn() -> Option<String>, tx: Sender<LogEvent>, stop: Arc<AtomicBool>) {
    let mut path: Option<PathBuf> = None;
    let mut offset = 0u64;
    let mut remainder = String::new();
    let mut parser = LineParser::default();
    let mut seen = Seen::default();
    #[cfg(windows)]
    let capture = super::debug_output::Capture::start();
    // The game's process, whose debug output is its log.
    #[cfg(windows)]
    let mut game_pid: Option<u32> = None;
    #[cfg(not(windows))]
    let mut proton = super::proton_log::ProtonLog::default();
    let mut server: Option<ServerLog> = None;
    let mut ticks_since_resolve = 20;
    while !stop.load(Ordering::Relaxed) {
        if let Some(latest) = changes.try_iter().last() {
            override_path = latest;
            ticks_since_resolve = 20;
        }
        // Re-resolve every ~10 s: the newest log wins when several prefixes exist.
        if ticks_since_resolve >= 20 {
            ticks_since_resolve = 0;
            // Tests follow only the files they write: the running game's live
            // output would mix its own events in.
            #[cfg(windows)]
            if !cfg!(test) {
                game_pid = wf_api::game_pid();
            }
            #[cfg(not(windows))]
            if !cfg!(test) {
                proton.resolve();
            }
            let addr = live_server();
            if addr.as_deref() != server.as_ref().map(ServerLog::addr) {
                server = addr.map(ServerLog::new);
            }
            let found = ee_log_path::resolve(override_path.as_deref());
            if found != path {
                offset = found.as_ref().and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len()).unwrap_or(0);
                remainder.clear();
                path = found.clone();
                log::info!("EE.log: {}", path.as_ref().map(|p| p.display().to_string()).unwrap_or("not found".into()));
                if tx.send(LogEvent::Attached(found)).is_err() {
                    return;
                }
                // Only the login state is caught up: older whispers and trades
                // were already handled (or missed) and would only repeat.
                let seen = path.as_deref().map(catch_up).unwrap_or_default();
                if (seen.logged_in && tx.send(LogEvent::LoginComplete).is_err())
                    || seen.name.is_some_and(|n| tx.send(LogEvent::PlayerName(n)).is_err())
                    || seen.language.is_some_and(|l| tx.send(LogEvent::GameLanguage(l)).is_err())
                {
                    return;
                }
            }
        }
        ticks_since_resolve += 1;

        if let Some(p) = &path
            && let Ok(mut file) = std::fs::File::open(p)
        {
            let len = file.metadata().map(|m| m.len()).unwrap_or(0);
            if len < offset {
                offset = 0;
                remainder.clear();
                let _ = tx.send(LogEvent::GameStarted);
            }
            let mut loops = 0;
            while offset < len && loops < 8 {
                loops += 1;
                let to_read = (len - offset).min(MAX_READ_BYTES);
                let mut buf = vec![0u8; to_read as usize];
                if file.seek(SeekFrom::Start(offset)).is_err() || file.read_exact(&mut buf).is_err() {
                    break;
                }
                offset += to_read;
                remainder.push_str(&String::from_utf8_lossy(&buf));
                let mut events = Vec::new();
                while let Some(nl) = remainder.find('\n') {
                    let line: String = remainder.drain(..=nl).collect();
                    let line = line.trim_end_matches(['\n', '\r']);
                    if !seen.take(line) {
                        parser.handle(line, &mut events);
                    }
                }
                for e in events {
                    if tx.send(e).is_err() {
                        return;
                    }
                }
            }
        }
        // Between EE.log checks: the game's live debug output where there is
        // one (handled as it comes), else just the pause. A wf-api server's
        // first: chosen in settings, it is how a game in Wine on macOS is heard.
        if let Some(server) = server.as_mut().filter(|s| s.available()) {
            let until = std::time::Instant::now() + EE_LOG_POLL;
            loop {
                let mut events = Vec::new();
                for text in server.read() {
                    for line in debug_lines(&text) {
                        seen.add(line);
                        parser.handle(line, &mut events);
                    }
                }
                for e in events {
                    if tx.send(e).is_err() {
                        return;
                    }
                }
                if !server.available() || std::time::Instant::now() >= until {
                    break;
                }
                std::thread::sleep(LIVE_POLL);
            }
            if server.available() {
                continue;
            }
        }
        #[cfg(windows)]
        if let Some(capture) = &capture {
            let until = std::time::Instant::now() + EE_LOG_POLL;
            while let Some(wait) = until.checked_duration_since(std::time::Instant::now()) {
                let Ok((pid, text)) = capture.recv(wait) else { break };
                if Some(pid) != game_pid {
                    continue;
                }
                let mut events = Vec::new();
                for line in debug_lines(&text) {
                    seen.add(line);
                    parser.handle(line, &mut events);
                }
                for e in events {
                    if tx.send(e).is_err() {
                        return;
                    }
                }
            }
            continue;
        }
        #[cfg(not(windows))]
        if proton.found() {
            let until = std::time::Instant::now() + EE_LOG_POLL;
            loop {
                let mut events = Vec::new();
                for text in proton.read() {
                    match text {
                        super::proton_log::DebugText::Whole(text) => {
                            for line in debug_lines(&text) {
                                seen.add(line);
                                parser.handle(line, &mut events);
                            }
                        }
                        // EE.log's whole copy isn't marked seen: it's read later.
                        super::proton_log::DebugText::Cut(start) => parser.cut(&start),
                    }
                }
                for e in events {
                    if tx.send(e).is_err() {
                        return;
                    }
                }
                if std::time::Instant::now() >= until {
                    break;
                }
                std::thread::sleep(LIVE_POLL);
            }
            continue;
        }
        std::thread::sleep(EE_LOG_POLL);
    }
}

/// How often Proton's log, or a wf-api server's, is read for new lines.
const LIVE_POLL: std::time::Duration = std::time::Duration::from_millis(100);

/// One debug string's lines, as EE.log splits them (a dialog's text spans
/// several, each ending in `\n`).
fn debug_lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n').map(|l| l.trim_end_matches('\r')).filter(|l| !l.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::arbi_run::ArbiStep;

    #[test]
    fn changing_the_file_keeps_an_open_reroll() {
        use std::fs;
        use std::time::Duration;

        let dir = std::env::temp_dir().join(format!("ff-reroll-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let first = dir.join("first.log");
        let second = dir.join("second.log");
        fs::write(&first, "").unwrap();
        fs::write(&second, "1.000 Sys [Info]: OnInventoryResults completed\n").unwrap();
        let (tx, rx) = unbounded();
        let monitor = spawn(Some(first.to_string_lossy().into_owned()), || None, tx);
        let next = || rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(next(), LogEvent::Attached(Some(path)) if path == first));
        // The sync event confirms the monitor has processed the screen opening.
        fs::write(&first, concat!(
            "5.000 Sys [Info]: Created /Lotus/Interface/OmegaRerollSelection.swf\n",
            "5.100 Sys [Info]: OnInventoryResults completed\n",
        )).unwrap();
        assert!(matches!(next(), LogEvent::InventorySynced));
        monitor.set_path(Some(second.to_string_lossy().into_owned()));
        assert!(matches!(next(), LogEvent::Attached(Some(path)) if path == second));
        use std::io::Write;
        let mut file = fs::OpenOptions::new().append(true).open(&second).unwrap();
        file.write_all(concat!(
            "6.000 Script [Info]: Dialog.lua: Dialog::CreateOkCancel(description=Cycle it for 900?, title= Confirm)\n",
            "6.500 Script [Info]: Dialog.lua: Dialog::SendResult(4)\n",
            "6.625 Script [Info]: Dialog.lua: Dialog::CreateOkCancel(description=/Lotus/Language/Menu/NavBar_QuickMatchPleaseWait, title= wait)\n",
        ).as_bytes()).unwrap();
        assert!(matches!(next(), LogEvent::RivenCycled));
        monitor.stop();
        drop(file);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn finds_an_earlier_login() {
        let dir = std::env::temp_dir().join(format!("ff-eelog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("EE.log");
        std::fs::write(&log, b"1.0 Sys [Info]: boot\n\xff\xfe junk\n12.3 Sys [Info]: Logging in as Tenno\n").unwrap();
        assert_eq!(catch_up(&log), CaughtUp { logged_in: true, ..Default::default() });
        std::fs::write(&log, b"1.0 Sys [Info]: boot\n2.382 Sys [Info]: Using language: _de\r\n2.0 Sys [Info]: Logged in Tenno\r\n").unwrap();
        assert_eq!(catch_up(&log), CaughtUp { logged_in: false, name: Some("Tenno".into()), language: Some("de".into()) });
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn follows_an_arbitrations_drones() {
        let lines = [
            r#"380.383 Net [Info]: Set squad mission: {"name":"ClanNode21_EliteAlert"}"#,
            "384.638 Net [Info]: Set squad mission: ",
            r#"388.898 Net [Info]: Set squad mission: {"difficulty":1,"name":"ClanNode21_EliteAlert"}"#,
            "393.796 Script [Info]: ThemedSquadOverlay.lua: Mission name: Kelashin (Neptune) - Arbitration",
            "398.055 Sys [Info]: ===[ Game successfully connected to: /Lotus/Levels/Proc/Infestation/InfestedCorpusShipSurvival/VIZ.lp ]===",
            "413.161 AI [Info]: OnAgentCreated /Npc/CorpusEliteShieldDroneAgent14 Live 9 Spawned 2 Ticking 5 Paused 4",
            "473.162 Script [Info]: Arbitration.lua: Destroying CorpusEliteShieldDroneAvatar38 for not seeing a player for 20sec, 60.0sec after creation",
            "1960.384 Sys [Info]: EOM missionLocationUnlocked=1",
            // The player leaving the hub later isn't the run's abort.
            "2108.691 Script [Info]: TopMenu.lua: Abort: in hub (1)",
            r#"2004.604 Net [Info]: Set squad mission: {"difficulty":0.5,"name":"SaturnHUB_HUB"}"#,
            "2014.283 Sys [Info]: ===[ Game successfully connected to: /Lotus/Levels/Proc/Hub/RelayStationHubMain/Y.lp ]===",
            "2020.000 AI [Info]: OnAgentCreated /Npc/CorpusEliteShieldDroneAgent99 Live 1",
        ];
        let mut parser = LineParser::default();
        let mut out = Vec::new();
        for line in lines {
            parser.handle(line, &mut out);
        }
        let arbi: Vec<_> = out
            .into_iter()
            .filter(|e| {
                matches!(
                    e,
                    LogEvent::ArbitrationStarted { .. }
                        | LogEvent::Arbi(..)
                        | LogEvent::ArbitrationEnded { .. }
                )
            })
            .collect();
        assert_eq!(arbi.len(), 4);
        assert!(matches!(&arbi[0], LogEvent::ArbitrationStarted { at, node, name, tileset }
            if *at == 398.055 && node == "ClanNode21" && name.as_deref() == Some("Kelashin (Neptune) - Arbitration")
                && tileset.as_deref() == Some("InfestedCorpusShipSurvival")));
        assert!(matches!(&arbi[1], LogEvent::Arbi(t, ArbiStep::Spawn(s)) if *t == 413.161 && s.is_drone()));
        assert!(matches!(arbi[2], LogEvent::Arbi(t, ArbiStep::DroneDespawned) if t == 473.162));
        assert!(matches!(arbi[3], LogEvent::ArbitrationEnded { at, completed: true } if at == 1960.384));
    }

    #[test]
    fn a_new_session_drops_the_old_ones_arbitration() {
        let lines = [
            r#"5000.000 Net [Info]: Set squad mission: {"name":"ClanNode21_EliteAlert"}"#,
            "5010.000 Sys [Info]: ===[ Game successfully connected to: /Lotus/Levels/Proc/Infestation/InfestedCorpusShipSurvival/VIZ.lp ]===",
            // Another game's log: its clock started over.
            "90.000 AI [Info]: OnAgentCreated /Npc/CorpusEliteShieldDroneAgent14 Live 9 Spawned 2 Ticking 5 Paused 4",
            "100.000 Sys [Info]: EOM missionLocationUnlocked=1",
        ];
        let mut parser = LineParser::default();
        let mut out = Vec::new();
        for line in lines {
            parser.handle(line, &mut out);
        }
        let arbi: Vec<_> = out
            .iter()
            .filter(|e| matches!(e, LogEvent::ArbitrationStarted { .. } | LogEvent::Arbi(..) | LogEvent::ArbitrationEnded { .. }))
            .collect();
        assert!(matches!(arbi[..], [LogEvent::ArbitrationStarted { at, .. }] if *at == 5010.0), "{arbi:?}");
    }

    #[test]
    fn an_aborted_arbitration_is_not_completed() {
        let lines = [
            r#"9255.277 Net [Info]: Set squad mission: {"name":"SolNode147_EliteAlert"}"#,
            "9264.232 Sys [Info]: ===[ Game successfully connected to: /Lotus/Levels/Proc/Grineer/GrineerShipyardsInterception/ANkE.lp ]===",
            "9269.615 Script [Info]: TopMenu.lua: Abort: host/no session",
            "9269.615 Sys [Info]: EOM missionLocationUnlocked=1",
        ];
        let mut parser = LineParser::default();
        let mut out = Vec::new();
        for line in lines {
            parser.handle(line, &mut out);
        }
        let ends: Vec<_> = out.iter().filter(|e| matches!(e, LogEvent::ArbitrationEnded { .. })).collect();
        assert!(matches!(ends[..], [LogEvent::ArbitrationEnded { at, completed: false }] if *at == 9269.615));
    }

    #[test]
    fn the_debug_outputs_lines_are_skipped_in_ee_log() {
        let mut seen = Seen::default();
        let text = "45.236 Script [Info]: Dialog.lua: Dialog::SendResult(4)\nPlatinum x 45\nPlatinum x 45\n";
        for line in debug_lines(text) {
            seen.add(line);
        }
        // EE.log's copy arrives later: each line once, repeats counted.
        assert!(seen.take("45.236 Script [Info]: Dialog.lua: Dialog::SendResult(4)"));
        assert!(seen.take("Platinum x 45"));
        assert!(seen.take("Platinum x 45"));
        assert!(!seen.take("Platinum x 45"));
        // A line the capture missed still counts.
        assert!(!seen.take("50.000 Sys [Info]: OnInventoryResults completed in 71ms"));
        assert!(seen.counts.is_empty());
    }

    #[test]
    fn remembers_a_bounded_number_of_lines() {
        let mut seen = Seen::default();
        for i in 0..Seen::MAX + 5 {
            seen.add(&format!("{i} Sys [Info]: line"));
        }
        assert_eq!(seen.order.len(), Seen::MAX);
        assert!(!seen.take("0 Sys [Info]: line"), "the oldest are forgotten");
        assert!(seen.take(&format!("{} Sys [Info]: line", Seen::MAX + 4)));
    }

    #[test]
    fn whisper() {
        let line = "123.4 Script [Info]: ChatRedux::AddTab: Adding tab with channel name: FTennoGuy\u{e000} to index 4";
        assert_eq!(parse_whisper_username(line).as_deref(), Some("TennoGuy"));
        assert_eq!(parse_whisper_username("ChatRedux::AddTab: Adding tab with channel name: RRegion to index 1"), None);
    }

    #[test]
    fn trade_flow() {
        let mut p = LineParser::default();
        let mut ev = Vec::new();
        for line in [
            "100.0 Script [Info]: Dialog.lua: Dialog::CreateOkCancel(description=Are you sure you want to accept this trade? You are offering:",
            "Ash Prime Systems Blueprint",
            "Lex Prime Barrel x 2",
            "and will receive from Buyer\u{e000} the following:",
            "Platinum x 45, title= leftItem=/Menu/Confirm_Item_Ok",
            "101.0 Script [Info]: Trade.lua: The trade was successful!",
        ] {
            p.handle(line, &mut ev);
        }
        let trade = ev
            .iter()
            .find_map(|e| match e {
                LogEvent::TradeCompleted(t) => Some(t.clone()),
                _ => None,
            })
            .expect("trade event");
        assert_eq!(trade.partner, "Buyer");
        assert_eq!(trade.kind, TradeKind::Sale);
        assert_eq!(trade.platinum, 45);
        assert_eq!(trade.items.len(), 2);
        assert_eq!(trade.items[1].count, 2);
    }

    /// The live log cut the dialog (a name with a platform glyph made it too
    /// long) and the success came live before EE.log's whole copy.
    #[test]
    fn trade_whose_dialog_the_live_log_cut() {
        let mut p = LineParser::default();
        let mut ev = Vec::new();
        p.cut("9315.810 Script [Info]: Dialog.lua: Dialog::CreateOkCancel(description=Are you sure you want to accept this trade? You are offering:\n\rPlatinum x 12");
        p.handle("9320.175 Script [Info]: Dialog.lua: Dialog::CreateOk(description=The trade was successful!, title= leftItem=/Menu/Confirm_Item_Ok)", &mut ev);
        assert!(ev.is_empty());
        for line in [
            "9315.810 Script [Info]: Dialog.lua: Dialog::CreateOkCancel(description=Are you sure you want to accept this trade? You are offering:",
            "\rPlatinum x 12\r",
            "and will receive from therminator435\u{e000} the following:",
            "\rBallistica Prime Lower Limb, title= leftItem=/Menu/Confirm_Item_Ok, rightItem=/Menu/Confirm_Item_Cancel)",
        ] {
            p.handle(line, &mut ev);
        }
        let [LogEvent::TradeCompleted(trade)] = ev.as_slice() else { panic!("one trade: {ev:?}") };
        assert_eq!((trade.partner.as_str(), trade.kind, trade.platinum), ("therminator435", TradeKind::Purchase, 12));
        assert_eq!(trade.items[0].name, "Ballistica Prime Lower Limb");
    }

    #[test]
    fn inventory_change_events() {
        let mut p = LineParser::default();
        let mut ev = Vec::new();
        for line in [
            "25185.383 Sys [Info]: OnInventoryResults completed in 71ms",
            "25200.508 Sys [Info]: Created /Lotus/Interface/PurchaseCelebration.swf",
            "25213.996 Script [Info]: TopMenu.lua: Abort: in hub (1)",
            "25216.617 Sys [Info]: SyncInventoryFromDB",
        ] {
            p.handle(line, &mut ev);
        }
        assert!(matches!(ev.as_slice(), [LogEvent::InventorySynced, LogEvent::PurchaseCompleted, LogEvent::MissionEnded]));
    }

    #[test]
    fn a_cut_question_leaves_the_request_unknown() {
        // From a real Proton log, game in Ukrainian: the cycle's question
        // ("…за 900?") is cut before its cost; an earlier choice's question
        // didn't have one either, so it mustn't decide.
        let mut p = LineParser::default();
        let mut ev = Vec::new();
        p.handle("49.171 Sys [Info]: Created /Lotus/Interface/OmegaRerollSelection.swf", &mut ev);
        p.handle("69.183 Script [Info]: Dialog.lua: Dialog::CreateOkCancel(description=Choose?, title= leftItem=/Menu/Confirm_Item_Yes, rightItem=/Menu/Confirm_Item_No)", &mut ev);
        p.cut("71.529 Script [Info]: Dialog.lua: Dialog::CreateOkCancel(description=\u{417}\u{43c}\u{456}\u{43d}\u{438}\u{442}\u{438} \u{445}\u{430}\u{440}");
        p.handle("72.295 Script [Info]: Dialog.lua: Dialog::SendResult(4)", &mut ev);
        p.handle("72.421 Script [Info]: Dialog.lua: Dialog::CreateOkCancel(description=/Lotus/Language/Menu/NavBar_QuickMatchPleaseWait, title= leftItem=nil, rightItem=nil)", &mut ev);
        // The next question is cut too, and EE.log's whole copy of the first
        // arrives before its answer: still unknown.
        p.cut("80.000 Script [Info]: Dialog.lua: Dialog::CreateOkCancel(description=\u{417}\u{443}\u{43f}");
        p.handle("71.529 Script [Info]: Dialog.lua: Dialog::CreateOkCancel(description=Cycle it for 900?, title= leftItem=/Menu/Confirm_Item_Yes, rightItem=/Menu/Confirm_Item_No)", &mut ev);
        p.handle("81.000 Script [Info]: Dialog.lua: Dialog::SendResult(4)", &mut ev);
        p.handle("81.125 Script [Info]: Dialog.lua: Dialog::CreateOkCancel(description=/Lotus/Language/Menu/NavBar_QuickMatchPleaseWait, title= leftItem=nil, rightItem=nil)", &mut ev);
        assert!(matches!(ev.as_slice(), [LogEvent::RivenSent, LogEvent::RivenSent]));

        // The game restarted (its clock with it): a new screen's dialogs count.
        ev.clear();
        p.handle("5.000 Sys [Info]: Created /Lotus/Interface/OmegaRerollSelection.swf", &mut ev);
        p.handle("6.000 Script [Info]: Dialog.lua: Dialog::CreateOkCancel(description=Cycle it for 900?, title= leftItem=/Menu/Confirm_Item_Yes, rightItem=/Menu/Confirm_Item_No)", &mut ev);
        p.handle("6.500 Script [Info]: Dialog.lua: Dialog::SendResult(4)", &mut ev);
        p.handle("6.625 Script [Info]: Dialog.lua: Dialog::CreateOkCancel(description=/Lotus/Language/Menu/NavBar_QuickMatchPleaseWait, title= leftItem=nil, rightItem=nil)", &mut ev);
        assert!(matches!(ev.as_slice(), [LogEvent::RivenCycled]));
    }

    #[test]
    fn riven_cycle_events() {
        // From a real log: the screen opens, a cycle is confirmed, then the
        // new roll is chosen; each request shows the wait dialog.
        let mut p = LineParser::default();
        let mut ev = Vec::new();
        let wait = |t: &str| format!("{t} Script [Info]: Dialog.lua: Dialog::CreateOkCancel(description=/Lotus/Language/Menu/NavBar_QuickMatchPleaseWait, title= leftItem=nil, rightItem=nil)");
        let ask = |t: &str, q: &str| format!("{t} Script [Info]: Dialog.lua: Dialog::CreateOkCancel(description={q}, title= leftItem=/Menu/Confirm_Item_Yes, rightItem=/Menu/Confirm_Item_No)");
        let answer = |t: &str, yes: bool| format!("{t} Script [Info]: Dialog.lua: Dialog::SendResult({})", if yes { 4 } else { 5 });
        for line in [
            // Before the screen: not a cycle.
            answer("30.000", true),
            wait("30.120"),
            "42.894 Sys [Info]: Created /Lotus/Interface/OmegaRerollSelection.swf".to_string(),
            ask("44.553", "Are you sure you want to cycle Caustacyst Acriata for 3,500?"),
            answer("45.236", true),
            wait("45.361"),
            // "No" to the choice sends nothing; "Yes" sends it.
            ask("465.280", "Cycle Riven into current selection?"),
            answer("467.877", false),
            ask("469.527", "Cycle Riven into current selection?"),
            answer("470.121", true),
            wait("470.246"),
            // A wait no "Yes" sent (matchmaking): not a cycle.
            wait("480.000"),
            // Translated: the cost's digits still tell the cycle.
            ask("500.000", "Ви впевнені, що хочете змінити Nukor Acri-gelilis за 7 000?"),
            answer("500.500", true),
            wait("500.625"),
        ] {
            p.handle(&line, &mut ev);
        }
        assert!(matches!(ev.as_slice(), [LogEvent::RivenCycled, LogEvent::RivenChosen, LogEvent::RivenCycled]));
    }

    #[test]
    fn relic_reward_screen_events() {
        // From a real log: a squad of four forms, each relic loads, then a
        // client's reward screen (own reward named, the others only heard from).
        let mut p = LineParser::default();
        let mut ev = Vec::new();
        for line in [
            "1816.806 Sys [Info]: Resource load completed 0x3FAEC880 (/Lotus/StoreItems/Types/Game/Projections/T3VoidProjectionStyanaxPrimeBPlatinum) in one pass and 0.0s (I/O ~= 0.0%, inherited 22 of 22)",
            "4573.099 Sys [Info]: Resource load completed 0x42D3EAD0 (/Lotus/Types/Game/Projections/T2VoidProjectionGyrePrimeABronze) in one pass and 0.0s (I/O ~= 100%, inherited 18 of 19)",
            "4766.000 Net [Info]: AddSquadMember: 0xFFP, mm=A5B8994BC52180855820543A, squadCount=1",
            "4925.713 Net [Info]: AddSquadMember: LtDANICH, mm=A49752CEEEC536582498D9C5, squadCount=2",
            "4935.865 Sys [Info]: Resource load completed 0x42985780 (/Lotus/Types/Game/Projections/T2VoidProjectionGyrePrimeABronze) in one pass and 0.0s (I/O ~= 0.0%, inherited 18 of 19)",
            "4939.022 Sys [Info]: Resource load completed 0x429C9530 (/Lotus/Types/Game/Projections/T2VoidProjectionChromaZephyrVaultABronze) in one pass and 0.7s (I/O ~= 0.0%, inherited 10 of 19)",
            "4939.026 Sys [Info]: Resource load completed 0x429798B0 (/Lotus/Types/Game/Projections/T2VoidProjectionVorunaPrimeCPlatinum) in one pass and 0.0s (I/O ~= 0.4%, inherited 24 of 25)",
            "4940.000 Sys [Info]: Resource load completed 0x42985781 (/Lotus/Types/Game/Projections/T2VoidProjectionVorunaPrimeCPlatinum) in one pass and 0.0s",
            "5119.799 Sys [Info]: VoidProjections: OpenVoidProjectionRewardScreenRMI",
            "5124.819 Sys [Info]: VoidProjections: GetVoidProjectionRewards",
            "5125.012 Sys [Info]: VoidProjections: 5a4766b43ade7f7aa7dfabc5 gets reward /Lotus/StoreItems/Types/Recipes/WarframeRecipes/CalibanPrimeBlueprint",
            "5125.012 Sys [Info]: VoidProjections: Client got reward info from 5a4766b43ade7f7aa7dfabc5",
            "5125.012 Sys [Info]: VoidProjections: Still waiting on response from 5b68ad31113ac9a7db67263a",
            "5125.154 Sys [Info]: VoidProjections: Client got reward info from 5dc4266062a4510e9c5ef3ac",
            "5125.159 Sys [Info]: VoidProjections: Client got reward info from 5b68ad31113ac9a7db67263a",
            "5125.259 Sys [Info]: VoidProjections: Client got reward info from 65a7bd125042052d150a7c42",
            "5125.259 Script [Info]: ProjectionRewardChoice.lua: Got rewards",
            "5140.258 Script [Info]: ProjectionRewardChoice.lua: Relic reward screen shut down",
            "5140.266 Sys [Info]: VoidProjections: CloseVoidProjectionRewardScreen",
        ] {
            p.handle(line, &mut ev);
        }
        let loaded: Vec<&str> = ev.iter().filter_map(|e| if let LogEvent::RelicLoaded(r) = e { Some(r.as_str()) } else { None }).collect();
        // Not the browsed StoreItems relic; a repeat counts once per squad.
        assert_eq!(loaded.len(), 4);
        let shown = ev.iter().find_map(|e| if let LogEvent::RelicRewardsShown(r) = e { Some(r) } else { None }).unwrap();
        assert_eq!(shown.known, ["/Lotus/Types/Recipes/WarframeRecipes/CalibanPrimeBlueprint"]);
        assert_eq!(shown.players, 4);
        assert_eq!(
            shown.relics,
            [
                "/Lotus/Types/Game/Projections/T2VoidProjectionGyrePrimeABronze",
                "/Lotus/Types/Game/Projections/T2VoidProjectionChromaZephyrVaultABronze",
                "/Lotus/Types/Game/Projections/T2VoidProjectionVorunaPrimeCPlatinum",
            ],
            "the squad's relics: the one loaded before the squad formed is gone"
        );
        assert_eq!(ev.iter().filter(|e| matches!(e, LogEvent::RelicRewardsClosed)).count(), 1, "both close lines close it once");
    }

    #[test]
    fn glyphs_and_framework() {
        assert_eq!(strip_platform_glyphs("Name\u{e000}"), "Name");
        assert!(is_log_framework_line("11828.904 Script [Info]: Dialog.lua: x"));
        assert!(!is_log_framework_line("Lex Prime Barrel"));
        assert_eq!(strip_dialog_arg_tail("Platinum x 45, title= leftItem=/x"), "Platinum x 45");
    }
}
