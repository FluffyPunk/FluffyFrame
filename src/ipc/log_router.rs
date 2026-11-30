//! Routes EE.log events to side effects (original: `ipc/tradeWorkflow.ts`,
//! `ipc/messageNotificationIpc.ts`, the login hook in `apiHelperRunner.ts`),
//! and the arbitrations and Profit-Taker runs being played, saved once they end.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use chrono::Utc;
use crossbeam_channel::{Receiver, Sender, select, unbounded};
use fluffyframe_core::services::arbi_run::ArbiRun;
use fluffyframe_core::services::ee_log_monitor::{self, LogEvent, TradeKind};
use fluffyframe_core::services::notifications;
use fluffyframe_core::services::pt_run::{PtEvent, PtRun};
use fluffyframe_core::services::run_log::RunLog;
use fluffyframe_core::services::trade_tracker::{TradeEvent, TradeLog};

use super::{Emitter, Event, InventoryCmd, RewardCmd, Shared};
use crate::i18n::{tr, trf};

pub enum LogCmd {
    /// The EE.log path setting changed.
    Restart,
}

pub fn run(shared: Arc<Shared>, emitter: Emitter, rx: Receiver<LogCmd>, inventory: Sender<InventoryCmd>, rewards: Sender<RewardCmd>) {
    let mut trades = TradeLog::load();
    let mut runs = RunLog::load();
    let mut arbitration: Option<ArbiRun> = None;
    let mut profit_taker: Option<PtRun> = None;
    loop {
        let (tx, events) = unbounded();
        let path = shared.settings.read().unwrap().ee_log_path.clone();
        let monitor = ee_log_monitor::spawn(path, tx);
        let restart = loop {
            select! {
                recv(events) -> ev => {
                    let Ok(ev) = ev else { break false };
                    handle(&shared, &emitter, &inventory, &rewards, &mut trades, &ev);
                    track_arbitration(&emitter, &mut arbitration, &mut runs, &ev);
                    track_profit_taker(&emitter, &mut profit_taker, &mut runs, &ev);
                    emitter.emit(Event::Log(ev));
                }
                recv(rx) -> cmd => match cmd {
                    Ok(LogCmd::Restart) => break true,
                    Err(_) => break false,
                },
            }
        };
        monitor.stop();
        if !restart {
            return;
        }
    }
}

fn handle(
    shared: &Shared,
    emitter: &Emitter,
    inventory: &Sender<InventoryCmd>,
    rewards: &Sender<RewardCmd>,
    trades: &mut TradeLog,
    ev: &LogEvent,
) {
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
            let _ = rewards.send(RewardCmd::Language(language.clone()));
        }
        LogEvent::Attached(_)
        | LogEvent::ArbitrationStarted { .. }
        | LogEvent::ArbiDroneSpawned(_)
        | LogEvent::ArbiDroneDespawned(_)
        | LogEvent::ArbitrationEnded { .. }
        | LogEvent::ProfitTaker(..) => {}
    }
}

/// Follows a Profit-Taker run and saves it at the kill, or once the mission
/// ends without one (aborted).
fn track_profit_taker(emitter: &Emitter, run: &mut Option<PtRun>, runs: &mut RunLog, ev: &LogEvent) {
    let ended = match ev {
        LogEvent::ProfitTaker(at, PtEvent::Started) => {
            if let Some(old) = run.replace(PtRun::new(*at)) {
                save_profit_taker(emitter, &old, runs);
            }
            false
        }
        LogEvent::ProfitTaker(at, step) => run.as_mut().is_some_and(|r| r.apply(*at, step)),
        LogEvent::MissionEnded | LogEvent::GameStarted => run.is_some(),
        _ => false,
    };
    if ended && let Some(done) = run.take() {
        save_profit_taker(emitter, &done, runs);
    }
}

fn save_profit_taker(emitter: &Emitter, run: &PtRun, runs: &mut RunLog) {
    let record = run.record(Utc::now());
    runs.add_profit_taker(record.clone());
    runs.save();
    emitter.emit(Event::PtRunSaved(record));
}

/// Follows the arbitration being played, sends it to the UI as it changes,
/// and saves it once it ends.
fn track_arbitration(emitter: &Emitter, run: &mut Option<ArbiRun>, runs: &mut RunLog, ev: &LogEvent) {
    if let LogEvent::ArbitrationStarted { at, node, name } = ev {
        if let Some(mut old) = run.take() {
            old.cut_short();
            save_arbitration(emitter, &old, runs);
        }
        *run = Some(ArbiRun::new(node.clone(), name.clone(), *at));
    } else if !run.as_mut().is_some_and(|r| r.apply(ev)) {
        return;
    }
    let Some(current) = run else { return };
    emitter.emit(Event::ArbiRun(current.clone()));
    if current.ended.is_some() {
        save_arbitration(emitter, current, runs);
        *run = None;
    }
}

fn save_arbitration(emitter: &Emitter, run: &ArbiRun, runs: &mut RunLog) {
    let record = run.record(Utc::now());
    runs.add_arbitration(record.clone());
    runs.save();
    emitter.emit(Event::ArbiRunSaved(record));
}
