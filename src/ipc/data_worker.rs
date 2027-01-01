//! Game data, catalog, world state and schedule notifications
//! (original: `ipc/worldStateIpc.ts`, `ipc/arbiScheduleIpc.ts`, `services/relicDataUpdate.ts`).

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use crossbeam_channel::{Receiver, RecvTimeoutError};
use fluffyframe_core::config::constants::WORLD_STATE_REFRESH;
use fluffyframe_core::services::arbi_schedule::ArbiSchedule;
use fluffyframe_core::services::item_database::{ItemDb, ItemDbBuilder};
use fluffyframe_core::services::store_names::StoreNames;
use fluffyframe_core::services::syndicate_offers::SyndicateOffers;
use fluffyframe_core::services::weekly::{self, SpIncursions};
use fluffyframe_core::services::world_state::{self, BountySeed, WorldState};
use fluffyframe_core::services::bounty_cycle::{self, BountyBook};
use fluffyframe_core::services::underframe::UnderframeData;
use fluffyframe_core::services::{drop_data, wfcd_text, market_blueprints, notifications, region_mastery, public_export, riven_good_rolls, update_check, wfm_catalog};

use super::{Emitter, Event, Shared, ToastKind};
use crate::i18n::{tr, tr_any, trf};

pub enum DataCmd {
    RefreshWorld,
    LoadDrops,
    /// The rotation's seeded bounties and bounty text (see `bounty_cycle`).
    LoadBounties(Option<BountySeed>),
    /// Underframe's site data, for loadout share links (see `underframe`).
    LoadUnderframe,
    /// What each syndicate sells (see `syndicate_offers`).
    LoadSyndicateOffers,
    ReloadGameData,
    /// Game text for the interface language (see `wfcd_text`), after it changed.
    LoadGameText,
}

/// How often planet-cycle alerts are checked.
const CYCLE_CHECK: Duration = Duration::from_secs(10);

/// How often GitHub is asked for a newer release: the app may stay open for days.
const UPDATE_CHECK: Duration = Duration::from_secs(6 * 60 * 60);

/// How long before a favorite arbitration starts to notify.
const ARBI_LEAD: chrono::Duration = chrono::Duration::minutes(5);

fn load_game_data(shared: &Shared, emitter: &Emitter) -> Option<Arc<ItemDb>> {
    emitter.emit(Event::Loading(Some(tr("Loading game data from DE…").into())));
    let mut builder = ItemDbBuilder::default();
    let result = public_export::load(
        &|name| emitter.emit(Event::Loading(Some(trf("Loading game data: {}", &[&name])))),
        |name, manifest| builder.add(name, manifest),
    );
    match result {
        Ok(()) => {
            let mut db = builder.finish();
            db.market_blueprints = market_blueprints::load();
            db.node_mastery = region_mastery::load();
            let db = Arc::new(db);
            *shared.db.write().unwrap() = Some(db.clone());
            emitter.emit(Event::GameData(db.clone()));
            Some(db)
        }
        Err(e) => {
            log::error!("game data: {e:#}");
            emitter.toast(ToastKind::Error, trf("Game data failed to load: {}", &[&e]));
            None
        }
    }
}

/// Game text for the interface language: item names from DE's export in that
/// language, then WFCD's world state text, minus what the fonts can't draw.
fn load_game_text(shared: &Shared, emitter: &Emitter, db: &ItemDb) {
    let code = shared.settings.read().unwrap().language.clone();
    let items = public_export::export_language(&code).map(|lang| {
        let local = public_export::load_names(lang);
        db.translated_names(&local, |n| trf("{} Blueprint", &[&n]), |n| trf("{} Set", &[&n]))
    });
    let text = match (items, wfcd_text::load(&code, db)) {
        (None, None) => None,
        (items, world) => {
            let mut text = items.unwrap_or_default();
            for (key, value) in world.into_iter().flatten() {
                text.entry(key).or_insert(value);
            }
            crate::theme::keep_drawable(&code, &mut text);
            Some(Arc::new(text))
        }
    };
    emitter.emit(Event::GameText { code, text });
}

fn check_update(emitter: &Emitter) {
    match update_check::newer_release() {
        Ok(Some(tag)) => emitter.emit(Event::UpdateAvailable(tag)),
        Ok(None) => {}
        Err(e) => log::warn!("update check: {e:#}"),
    }
}

pub fn run(shared: Arc<Shared>, emitter: Emitter, rx: Receiver<DataCmd>) {
    // First: one quick request, while the game data load below can take minutes.
    check_update(&emitter);
    let mut next_update = Instant::now() + UPDATE_CHECK;
    let mut db = load_game_data(&shared, &emitter);
    if let Some(db) = &db {
        load_game_text(&shared, &emitter, db);
    }

    emitter.emit(Event::Loading(Some(tr("Loading warframe.market catalog…").into())));
    match wfm_catalog::load() {
        Ok(c) => emitter.emit(Event::Catalog(Arc::new(c))),
        Err(e) => emitter.toast(ToastKind::Error, trf("warframe.market catalog unavailable: {}", &[&e])),
    }
    emitter.emit(Event::Loading(None));

    let arbi = match ArbiSchedule::load() {
        Ok(a) => {
            let a = Arc::new(a);
            emitter.emit(Event::Arbi(a.clone()));
            Some(a)
        }
        Err(e) => {
            log::warn!("arbitration schedule: {e:#}");
            None
        }
    };

    // Drop tables decide which relics are vaulted, so load them up front.
    match drop_data::DropIndex::load() {
        Ok(d) => emitter.emit(Event::Drops(Arc::new(d))),
        Err(e) => log::warn!("drop tables: {e:#}"),
    }

    match riven_good_rolls::GoodRolls::load() {
        Ok(g) => emitter.emit(Event::GoodRolls(Arc::new(g))),
        Err(e) => log::warn!("riven good rolls: {e:#}"),
    }
    // The game export and drop table JSON are parsed and dropped by now.
    crate::memory::trim();

    let mut notified_arbi: HashSet<i64> = HashSet::new();
    let mut seen_fissures: Option<HashSet<String>> = None;
    let mut cycle_watch = notifications::CycleWatch::default();
    // Cycles are clock math: checked often, so alerts and bell toggles take
    // effect within seconds, not at the next world fetch. Cetus (and the Cambion
    // Drift) also need the Ostron bounty expiry from the last fetch.
    let mut cetus_expiry = None;
    let mut next_cycles = Instant::now();
    let mut next_world = Instant::now();
    let mut sp_incursions: Option<SpIncursions> = None;
    let mut store_names: Option<StoreNames> = None;
    let mut modifier_text = wfcd_text::ModifierText::new();
    loop {
        if Instant::now() >= next_world {
            if let Some(db) = &db {
                match world_state::fetch_raw() {
                    Ok(raw) => {
                        let mut ws = world_state::parse(&raw, db);
                        add_weekly_extras(&mut ws, db, &mut sp_incursions, &mut store_names, &mut modifier_text);
                        notify_fissures(&shared, &ws, &mut seen_fissures);
                        cetus_expiry = ws.bounties.iter().find(|b| b.tag == "CetusSyndicate").and_then(|b| b.expiry).or(cetus_expiry);
                        emitter.emit(Event::World(Arc::new(ws)));
                    }
                    Err(e) => log::warn!("world state: {e:#}"),
                }
            }
            if let (Some(arbi), Some(db)) = (&arbi, &db) {
                notify_arbitration(&shared, arbi, db, &mut notified_arbi);
            }
            // Once a minute, hand back what every thread freed since (the world state
            // just parsed, inventory reloads, price lookups): glibc keeps it otherwise.
            crate::memory::trim();
            next_world = Instant::now() + WORLD_STATE_REFRESH;
        }
        if Instant::now() >= next_update {
            check_update(&emitter);
            next_update = Instant::now() + UPDATE_CHECK;
        }
        if Instant::now() >= next_cycles {
            notify_cycles(&shared, &mut cycle_watch, &world_state::cycles(Utc::now(), cetus_expiry));
            next_cycles = Instant::now() + CYCLE_CHECK;
        }
        let wait = next_world.min(next_cycles).min(next_update).saturating_duration_since(Instant::now()).max(Duration::from_millis(50));
        match rx.recv_timeout(wait) {
            Ok(DataCmd::RefreshWorld) => next_world = Instant::now(),
            Ok(DataCmd::ReloadGameData) => {
                db = load_game_data(&shared, &emitter).or(db);
                if let Some(db) = &db {
                    load_game_text(&shared, &emitter, db);
                }
                emitter.emit(Event::Loading(None));
                next_world = Instant::now();
            }
            Ok(DataCmd::LoadGameText) => {
                if let Some(db) = &db {
                    load_game_text(&shared, &emitter, db);
                }
            }
            Ok(DataCmd::LoadDrops) => {
                emitter.emit(Event::Loading(Some(tr("Loading drop tables…").into())));
                match drop_data::DropIndex::load() {
                    Ok(d) => emitter.emit(Event::Drops(Arc::new(d))),
                    Err(e) => emitter.toast(ToastKind::Error, trf("Drop tables unavailable: {}", &[&e])),
                }
                emitter.emit(Event::Loading(None));
            }
            Ok(DataCmd::LoadBounties(rotation)) => match bounty_cycle::load(rotation) {
                Ok(b) => emitter.emit(Event::Bounties(Arc::new(b))),
                Err(e) => {
                    log::warn!("bounty cycle: {e:#}");
                    emitter.emit(Event::Bounties(Arc::new(BountyBook { rotation, ..Default::default() })));
                }
            },
            Ok(DataCmd::LoadUnderframe) => match UnderframeData::load() {
                Ok(d) => emitter.emit(Event::Underframe(Some(Arc::new(d)))),
                Err(e) => {
                    log::warn!("underframe data: {e:#}");
                    emitter.toast(ToastKind::Error, trf("Underframe data unavailable: {}", &[&e]));
                    emitter.emit(Event::Underframe(None));
                }
            },
            Ok(DataCmd::LoadSyndicateOffers) => {
                let offers = db.as_deref().map(SyndicateOffers::load);
                match offers {
                    Some(Ok(o)) => emitter.emit(Event::SyndicateOffers(Some(Arc::new(o)))),
                    Some(Err(e)) => {
                        log::warn!("syndicate offers: {e:#}");
                        emitter.toast(ToastKind::Error, trf("Syndicate offerings unavailable: {}", &[&e]));
                        emitter.emit(Event::SyndicateOffers(None));
                    }
                    None => emitter.emit(Event::SyndicateOffers(None)),
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Weekly content from outside the world state: browse.wf's Steel Path
/// Incursions (one download covers years), Acrithis's stock from the wiki, and
/// names for the calendar's store-item rewards, which DE's export leaves unnamed,
/// and Archimedea modifiers' names and descriptions from WFCD (the world state
/// gives only their tags).
fn add_weekly_extras(
    ws: &mut WorldState,
    db: &ItemDb,
    sp: &mut Option<SpIncursions>,
    store_names: &mut Option<StoreNames>,
    modifier_text: &mut wfcd_text::ModifierText,
) {
    if modifier_text.is_empty() {
        *modifier_text = wfcd_text::modifier_text();
    }
    for m in ws.archimedea.iter_mut().flat_map(|a| a.modifiers_mut()) {
        if let Some((name, desc)) = modifier_text.get(&m.tag) {
            m.name.clone_from(name);
            m.desc.clone_from(desc);
        }
    }
    if sp.is_none() {
        match SpIncursions::load() {
            Ok(s) => *sp = Some(s),
            Err(e) => log::warn!("steel path incursions: {e:#}"),
        }
    }
    if let Some(sp) = sp {
        ws.sp_incursions = sp.today(Utc::now()).iter().map(|n| db.node_label(n)).collect();
    }
    if store_names.is_none() {
        match StoreNames::load() {
            Ok(n) => *store_names = Some(n),
            Err(e) => log::warn!("store item names: {e:#}"),
        }
    }
    if let (Some(names), Some(cal)) = (store_names.as_ref(), ws.calendar.as_mut()) {
        for c in cal.rewards.iter_mut().flat_map(|r| r.choices.iter_mut()) {
            if let Some((name, icon)) = names.get(&c.unique_name) {
                c.name = name.clone();
                // DE's own art when the export has it (Endo), else the store icon.
                c.icon = c.icon.take().or_else(|| icon.clone());
            }
        }
    }
    match weekly::ACRITHIS.load() {
        Ok(a) => ws.acrithis = Some(a),
        Err(e) => log::warn!("acrithis offerings: {e:#}"),
    }
    match weekly::NATAHGASA.load() {
        Ok(n) => ws.natahgasa = Some(n),
        Err(e) => log::warn!("natahgasa offerings: {e:#}"),
    }
}

fn notify_arbitration(shared: &Shared, arbi: &ArbiSchedule, db: &ItemDb, notified: &mut HashSet<i64>) {
    let settings = shared.settings.read().unwrap();
    if !settings.notify_arbitrations || settings.arbi_favorites.is_empty() {
        return;
    }
    let now = Utc::now();
    if let Some(slot) = arbi.next_on(now - chrono::Duration::minutes(1), &settings.arbi_favorites)
        && slot.start - now <= ARBI_LEAD
        && notified.insert(slot.start.timestamp())
    {
        let mission = db.regions.get(&slot.node_id).map(|r| r.mission_type.clone()).unwrap_or_default();
        notifications::send(
            tr("Favorite arbitration"),
            &trf("{} {} starts at {}", &[&crate::components::format::node(&db.node_label(&slot.node_id)), &tr_any(&mission), &slot.start.with_timezone(&chrono::Local).format("%H:%M")]),
        );
    }
}

fn notify_cycles(shared: &Shared, watch: &mut notifications::CycleWatch, cycles: &[world_state::Cycle]) {
    let (enabled, lead) = {
        let s = shared.settings.read().unwrap();
        (s.cycle_alerts.clone(), chrono::Duration::minutes(s.cycle_alert_minutes.into()))
    };
    use crate::components::format::cycle_text;
    for alert in watch.check(cycles, &enabled, lead, Utc::now()) {
        let (title, body) = match alert {
            notifications::CycleAlert::Began { cycle, state } => {
                (trf("{} cycle", &[&cycle_text(cycle)]), trf("{} has begun.", &[&cycle_text(state)]))
            }
            notifications::CycleAlert::Ahead { cycle, next, minutes } => {
                (trf("{} cycle", &[&cycle_text(cycle)]), trf("{} begins in {} min.", &[&cycle_text(next), &minutes]))
            }
        };
        notifications::send(&title, &body);
    }
}

fn notify_fissures(shared: &Shared, ws: &WorldState, seen: &mut Option<HashSet<String>>) {
    let ids: HashSet<String> = ws
        .fissures
        .iter()
        .map(|f| format!("{}|{}|{}|{:?}", f.node_id, f.tier, f.steel_path, f.expiry))
        .collect();
    let settings = shared.settings.read().unwrap();
    // The first fetch only primes the set: no burst of alerts on startup.
    if let Some(previous) = seen.as_ref()
        && settings.notify_fissures
        && !settings.fissure_alert_missions.is_empty()
    {
        for f in &ws.fissures {
            let id = format!("{}|{}|{}|{:?}", f.node_id, f.tier, f.steel_path, f.expiry);
            let wanted = settings.fissure_alert_missions.iter().any(|m| m.eq_ignore_ascii_case(&f.mission_type))
                && (!settings.fissure_alert_steel_path || f.steel_path);
            if wanted && !previous.contains(&id) {
                notifications::send(
                    tr("Void fissure"),
                    &trf("{} {}{} on {}", &[&tr_any(&f.tier), &tr_any(&f.mission_type), &(if f.steel_path { tr(" (Steel Path)") } else { "" }), &crate::components::format::node(&f.node)]),
                );
            }
        }
    }
    *seen = Some(ids);
}
