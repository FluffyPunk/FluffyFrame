//! Routes EE.log events to side effects (original: `ipc/tradeWorkflow.ts`,
//! `ipc/messageNotificationIpc.ts`, the login hook in `apiHelperRunner.ts`),
//! and the arbitrations, Profit-Taker runs and Eidolon hunts being played,
//! saved once they end.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use chrono::Utc;
use crossbeam_channel::{Receiver, Sender, select, unbounded};
use fluffyframe_core::config::settings::InventorySource;
use fluffyframe_core::services::ee_log_monitor::{self, Direction, LogEvent, TradeKind};
use fluffyframe_core::services::notifications;
use fluffyframe_core::services::run_log::{RunKind, RunLog};
use fluffyframe_core::services::run_tracker::{Finished, RunTracker, read_log};
use fluffyframe_core::services::trade_tracker::{TradeEvent, TradeLog};

use super::{Emitter, Event, InventoryCmd, MarketCmd, RewardCmd, Shared, ToastKind};
use crate::i18n::{tr, trf};

pub enum LogCmd {
    /// The EE.log path setting changed.
    PathChanged,
    /// Read a saved EE.log and keep the arbitrations in it not kept yet.
    ImportArbitrations(std::path::PathBuf),
    /// The Vitus Essence the player got from the arbitration that ended then.
    SetActualVitus { ended_at: chrono::DateTime<Utc>, vitus: Option<u32> },
    /// Forget a saved run (the Runs view's delete button).
    DeleteRun { kind: RunKind, ended_at: chrono::DateTime<Utc> },
}

/// The workers log events are passed on to.
pub struct Workers {
    pub inventory: Sender<InventoryCmd>,
    pub rewards: Sender<RewardCmd>,
    pub market: Sender<MarketCmd>,
}

pub fn run(shared: Arc<Shared>, emitter: Emitter, rx: Receiver<LogCmd>, workers: Workers) {
    let mut trades = TradeLog::load();
    // The game's language, from the log: trade dialogs name items in it.
    let mut game_language = None;
    let mut runs = RunLog::load();
    let mut tracker = RunTracker::default();
    let (mut monitor, mut events) = start_monitor(&shared);
    loop {
        select! {
            recv(events) -> ev => {
                // The monitor only hangs up on its own when its thread died (a
                // panic): follow the log again rather than drop every later command.
                let Ok(ev) = ev else {
                    log::error!("EE.log monitor stopped; restarting it");
                    monitor.stop();
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    (monitor, events) = start_monitor(&shared);
                    continue;
                };
                handle(&shared, &emitter, &workers, &mut trades, &mut game_language, &ev);
                let update = tracker.apply(&ev, Utc::now());
                if let Some(run) = update.arbitration {
                    emitter.emit(Event::ArbiRun(run));
                }
                if let Some(run) = update.profit_taker {
                    emitter.emit(Event::ProfitTaker(run));
                }
                if let Some(hunt) = update.hunt {
                    emitter.emit(Event::EidolonHunt(hunt));
                }
                for done in update.finished {
                    save_run(&emitter, &mut runs, done);
                }
                emitter.emit(Event::Log(ev));
            }
            recv(rx) -> cmd => match cmd {
                Ok(LogCmd::PathChanged) => monitor.set_path(shared.settings.read().unwrap().ee_log_path.clone()),
                Ok(LogCmd::ImportArbitrations(path)) => import_arbitrations(&emitter, &mut runs, &path),
                Ok(LogCmd::SetActualVitus { ended_at, vitus }) => {
                    if let Some(run) = runs.set_actual_vitus(ended_at, vitus) {
                        emitter.emit(Event::ArbiRunUpdated(run.clone()));
                        runs.save();
                    }
                }
                Ok(LogCmd::DeleteRun { kind, ended_at }) => {
                    if runs.remove(kind, ended_at) {
                        runs.save();
                        emitter.emit(Event::RunDeleted { kind, ended_at });
                    }
                }
                Err(_) => break,
            },
        }
    }
    monitor.stop();
}

/// Follows the EE.log the settings name (or the one found), plus the wf-api
/// server's live log when that is the inventory source and its log is on.
fn start_monitor(shared: &Arc<Shared>) -> (ee_log_monitor::MonitorHandle, Receiver<LogEvent>) {
    let (tx, events) = unbounded();
    let path = shared.settings.read().unwrap().ee_log_path.clone();
    let live_server = {
        let shared = shared.clone();
        move || {
            let s = shared.settings.read().unwrap();
            (s.inventory_source == InventorySource::Server && s.wf_api_log).then(|| s.wf_api_server.trim().to_string())
        }
    };
    (ee_log_monitor::spawn(path, live_server, tx), events)
}

fn handle(shared: &Shared, emitter: &Emitter, workers: &Workers, trades: &mut TradeLog, game_language: &mut Option<String>, ev: &LogEvent) {
    let Workers { inventory, rewards, market } = workers;
    match ev {
        LogEvent::LoginComplete => {
            shared.logged_in.store(true, Ordering::Relaxed);
            let _ = inventory.send(InventoryCmd::LoginDetected);
        }
        LogEvent::GameStarted => shared.logged_in.store(false, Ordering::Relaxed),
        LogEvent::PlayerName(name) => {
            let mut s = shared.settings.write().unwrap();
            if s.player_name.as_ref() != Some(name) {
                s.player_name = Some(name.clone());
                if let Err(e) = s.save() {
                    log::warn!("saving settings: {e}");
                }
            }
        }
        LogEvent::Whisper(from) => {
            if shared.settings.read().unwrap().notify_whispers {
                notifications::send(tr("New whisper"), &trf("{} sent you a message", &[&from]));
            }
        }
        LogEvent::TradeCompleted(trade) => {
            let at = Utc::now();
            if trades.record(trade.clone(), at) {
                trades.save();
                if shared.settings.read().unwrap().notify_trades {
                    let what = match trade.kind {
                        TradeKind::Sale => trf("Sold to {} for {}p", &[&trade.partner, &trade.platinum]),
                        TradeKind::Purchase => trf("Bought from {} for {}p", &[&trade.partner, &trade.platinum]),
                        TradeKind::Trade => trf("Traded with {}", &[&trade.partner]),
                    };
                    notifications::send(tr("Trade complete"), &what);
                }
                emitter.emit(Event::Trade(TradeEvent { at, trade: trade.clone() }));
                let _ = inventory.send(InventoryCmd::GameChanged("trade"));
                if shared.settings.read().unwrap().wfm_orders_follow_trades {
                    let moved = |d: Direction| trade.items.iter().filter(|i| i.direction == d).map(|i| (i.name.clone(), i.count)).collect::<Vec<_>>();
                    let (given, received) = (moved(Direction::Given), moved(Direction::Received));
                    if !given.is_empty() || !received.is_empty() {
                        let _ = market.send(MarketCmd::Traded { given, received, language: game_language.clone() });
                    }
                }
            }
        }
        // Things that change the inventory: re-read it (debounced by the worker).
        LogEvent::MissionEnded => {
            let _ = inventory.send(InventoryCmd::GameChanged("mission ended"));
        }
        LogEvent::InventorySynced => {
            let _ = inventory.send(InventoryCmd::GameChanged("game synced inventory"));
        }
        LogEvent::PurchaseCompleted => {
            let _ = inventory.send(InventoryCmd::GameChanged("purchase"));
        }
        LogEvent::RivenCycled => {
            let _ = inventory.send(InventoryCmd::RivenCycleSent { pending: Some(true) });
        }
        LogEvent::RivenChosen => {
            let _ = inventory.send(InventoryCmd::RivenCycleSent { pending: Some(false) });
        }
        LogEvent::RivenSent => {
            let _ = inventory.send(InventoryCmd::RivenCycleSent { pending: None });
        }
        LogEvent::RelicLoaded(_) => {
            let _ = rewards.send(RewardCmd::Prepare);
        }
        LogEvent::RelicRewardsShown(screen) => {
            let _ = rewards.send(RewardCmd::Shown(screen.clone()));
        }
        LogEvent::RelicRewardsClosed => {
            let _ = rewards.send(RewardCmd::Closed);
        }
        LogEvent::GameLanguage(language) => {
            *game_language = Some(language.clone());
            let _ = rewards.send(RewardCmd::Language(language.clone()));
        }
        LogEvent::Attached(_)
        | LogEvent::ArbitrationStarted { .. }
        | LogEvent::Arbi(..)
        | LogEvent::ArbitrationEnded { .. }
        | LogEvent::ProfitTaker(..)
        | LogEvent::Eidolon(..) => {}
    }
}

/// Keeps a saved log's arbitrations (arbi.guide's "Analyze EE.log") and says
/// how many were new.
fn import_arbitrations(emitter: &Emitter, runs: &mut RunLog, path: &std::path::Path) {
    let text = match std::fs::read(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) => {
            emitter.toast(ToastKind::Error, trf("Couldn't read {}: {}", &[&path.display(), &e]));
            return;
        }
    };
    // Without the log's clock line, its runs are stamped from when it was last written.
    let written = std::fs::metadata(path).and_then(|m| m.modified()).map(chrono::DateTime::<Utc>::from).unwrap_or_else(|_| Utc::now());
    let found: Vec<_> = read_log(&text, written)
        .into_iter()
        .filter_map(|done| match done {
            Finished::Arbitration(r) => Some(*r),
            _ => None,
        })
        .collect();
    let total = found.len();
    let added = runs.merge_arbitrations(found);
    if !added.is_empty() {
        runs.save();
    }
    let new = added.len();
    if new > 0 {
        emitter.emit(Event::ArbiRunsImported(added));
    }
    let kind = if total == 0 { ToastKind::Info } else { ToastKind::Success };
    emitter.toast(kind, trf("{0} arbitrations in the log, {1} new", &[&total, &new]));
}

/// Saves a finished run and tells the UI.
fn save_run(emitter: &Emitter, runs: &mut RunLog, done: Finished) {
    let event = match done {
        Finished::Arbitration(r) => {
            runs.add_arbitration((*r).clone());
            Event::ArbiRunSaved(*r)
        }
        Finished::ProfitTaker(r) => {
            runs.add_profit_taker(r.clone());
            Event::PtRunSaved(r)
        }
        Finished::Eidolons(r) => {
            runs.add_eidolons(r.clone());
            Event::EidolonRunSaved(r)
        }
    };
    runs.save();
    emitter.emit(event);
}
