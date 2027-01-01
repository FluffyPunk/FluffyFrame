//! Services, mirroring the original `services/` folder. Each module notes the
//! TypeScript file(s) it replaces.

// Infrastructure
pub mod atomic_file;
pub mod http;
pub mod image_cache;
pub mod json_cache;
pub mod logger;

// Game data
pub mod drop_data;
pub(crate) mod game_rng;
pub mod item_database;
pub mod market_blueprints;
pub mod public_export;
pub mod store_names;
pub mod region_mastery;
pub mod riven_data;
pub mod riven_good_rolls;
pub mod wiki_art;

// Inventory
pub mod api_helper_runner;
pub mod inventory;
pub mod invigorations;
pub mod inventory_import;
pub mod loadouts;
pub mod underframe;

// Derived inventory views
pub mod foundry;
pub mod full_sets;
pub mod incarnon;
pub mod mastery_helper;
pub mod relic_service;
pub mod rivens;
pub mod unlocks;

// The relic reward screen
pub mod ocr;
pub mod relic_rewards;

// warframe.market
pub mod wfm_catalog;
pub mod wfm_client;
pub mod wfm_orders;
pub mod wfm_presence;
pub mod wfm_reviews;
pub mod wfm_riven_search;
pub mod wfm_stats_price;
pub mod wfm_statistics;

// World
pub mod arbi_schedule;
pub mod syndicate_offers;
pub mod bounty_cycle;
pub mod deepmines;
pub mod weekly;
pub mod world_state;
pub mod wfcd_text;

// EE.log and trackers
pub mod arbi_run;
#[cfg(windows)]
pub mod debug_output;
pub mod ee_log_monitor;
pub mod ee_log_path;
pub mod eidolon_run;
#[cfg(not(windows))]
pub mod proton_log;
pub mod pt_run;
pub mod run_log;
pub mod run_tracker;
pub mod server_log;
pub mod stats_tracker;
pub mod trade_tracker;

// Desktop integration
pub mod notifications;
pub mod open_path;
pub mod update_check;
pub mod warframe_status;
