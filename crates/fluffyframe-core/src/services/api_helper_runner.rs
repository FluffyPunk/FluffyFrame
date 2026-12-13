//! Automatic inventory reads from the running game (original:
//! `services/apiHelperRunner.ts`, `gameMemoryAuthz.ts`, `gameMemoryWin.ts`).
//!
//! The original downloaded Sainan's helper binary on Windows and scanned memory
//! in-process on Linux. Here both platforms use the `wf-api` crate (FluffyPunk's
//! wf-api-rust) directly, so there is nothing to download. A game this app can't
//! scan (a Wine bottle on macOS, another machine) is read through wf-api-rust's
//! `serve` endpoint instead: `GET /inventory` and `GET /health`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use wf_api::{ApiError, Authz};

use super::inventory::Inventory;
use super::{http, inventory_import};
use crate::config::constants::HELPER_LOCAL_FAILURE_RETRY;
use crate::config::settings::InventorySource;

/// Why a run failed, in the original's terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunFailure {
    GameNotRunning,
    AccessDenied,
    NotLoggedIn,
    TokenNotFound,
    ReadDenied,
    Network,
    InvalidResponse,
    /// The wf-api server can't be reached, or refused the request itself.
    Server,
}

impl RunFailure {
    pub fn from_error(e: &ApiError, logged_in: bool) -> Self {
        match e {
            ApiError::GameNotRunning => RunFailure::GameNotRunning,
            ApiError::AccessDenied(_) => RunFailure::AccessDenied,
            // Exit 3 conflates the login screen with a failed scan; EE.log tells them apart.
            ApiError::TokenNotFound if logged_in => RunFailure::TokenNotFound,
            ApiError::TokenNotFound => RunFailure::NotLoggedIn,
            ApiError::ReadDenied(_) => RunFailure::ReadDenied,
            ApiError::Request(_) => RunFailure::Network,
            ApiError::InvalidResponse(_) => RunFailure::InvalidResponse,
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            RunFailure::GameNotRunning => "Waiting for the game: start Warframe and finish logging in.",
            RunFailure::AccessDenied => {
                "Access denied: Warframe may be running as administrator. Restart it without elevation."
            }
            RunFailure::NotLoggedIn => "Warframe is at the login screen. Log in and the inventory will follow.",
            RunFailure::TokenNotFound => "Login token not found: restart Warframe and try again.",
            RunFailure::ReadDenied => {
                "Reading game memory was denied. On Linux run `sudo setcap cap_sys_ptrace+ep <fluffyframe binary>` \
                 or `sudo sysctl kernel.yama.ptrace_scope=0`."
            }
            RunFailure::Network => "Could not reach DE's inventory API. It will retry.",
            RunFailure::InvalidResponse => "DE's inventory API returned an unexpected response.",
            RunFailure::Server => {
                "Could not read from the wf-api server: check the address and that `wf-api-rust serve` is running there."
            }
        }
    }

    /// Failures that resolve on their own within minutes retry sooner.
    pub fn retries_fast(self) -> bool {
        matches!(
            self,
            RunFailure::GameNotRunning | RunFailure::AccessDenied | RunFailure::NotLoggedIn | RunFailure::Server
        )
    }
}

#[derive(Debug, Clone, Default)]
pub struct HelperStatus {
    pub running: bool,
    pub last_run: Option<chrono::DateTime<Utc>>,
    pub last_ok: Option<bool>,
    pub last_failure: Option<RunFailure>,
    pub last_error: Option<String>,
}

/// A read reusing the auth string an earlier one found (`authz`): scanning
/// the game's memory is most of a read, the download alone is quick. A stale
/// string (the game logged in again) fails the download or isn't answered
/// with an inventory; the memory is then scanned again and `authz` updated.
pub fn run_reusing(authz: &mut Option<Authz>, logged_in: bool) -> Result<Inventory, (RunFailure, String)> {
    let started = Instant::now();
    if let Some(known) = authz.as_ref()
        && let Ok(text) = wf_api::download_inventory(known)
        && let Ok(inv) = finish(&text, InventorySource::Game, started)
    {
        return Ok(inv);
    }
    let err = |e: ApiError| (RunFailure::from_error(&e, logged_in), e.to_string());
    let found = wf_api::find_authz(&mut wf_api::open_game().map_err(err)?).map_err(err)?;
    let text = wf_api::download_inventory(&found).map_err(err)?;
    *authz = Some(found);
    finish(&text, InventorySource::Game, started)
}

/// A read from the wf-api server at `addr` (`<host>:<port>`). The server keeps
/// and reuses the auth string itself; its errors are `{"error", "code"}` with
/// the CLI's exit codes, mapped to the same failures as a local read.
pub fn run_from_server(addr: &str, logged_in: bool) -> Result<Inventory, (RunFailure, String)> {
    let started = Instant::now();
    let url = server_url(addr, "inventory")
        .ok_or_else(|| (RunFailure::Server, format!("not a <host>:<port> address: {addr}")))?;
    let unreachable = |e: reqwest::Error| (RunFailure::Server, format!("wf-api server at {addr}: {e}"));
    let response = http::client().get(url).send().map_err(unreachable)?;
    let ok = response.status().is_success();
    let text = response.text().map_err(unreachable)?;
    if !ok {
        return Err(server_error(&text, logged_in));
    }
    finish(&text, InventorySource::Server, started)
}

/// The failure a server error body names, by the CLI exit code in it.
fn server_error(body: &str, logged_in: bool) -> (RunFailure, String) {
    let value: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    let message = value["error"].as_str().unwrap_or(body).to_string();
    let failure = match value["code"].as_u64() {
        Some(1) => RunFailure::GameNotRunning,
        Some(2) => RunFailure::AccessDenied,
        Some(3) if logged_in => RunFailure::TokenNotFound,
        Some(3) => RunFailure::NotLoggedIn,
        Some(4) => RunFailure::ReadDenied,
        Some(5) => RunFailure::Network,
        Some(6) => RunFailure::InvalidResponse,
        // 0: the server refused the request itself (e.g. its Host check).
        _ => RunFailure::Server,
    };
    (failure, message)
}

/// Whether `addr` is a `<host>:<port>` the server can be reached at.
pub fn server_addr_valid(addr: &str) -> bool {
    server_url(addr, "").is_some()
}

pub(crate) fn server_url(addr: &str, path: &str) -> Option<String> {
    let addr = addr.trim();
    let (host, port) = addr.rsplit_once(':')?;
    let host_ok = !host.is_empty() && !host.contains(['/', '@', ' ']);
    (host_ok && port.parse::<u16>().is_ok_and(|p| p != 0)).then(|| format!("http://{addr}/{path}"))
}

/// Parses a downloaded inventory and persists the snapshot.
fn finish(text: &str, source: InventorySource, started: Instant) -> Result<Inventory, (RunFailure, String)> {
    let mut inv = Inventory::parse_text(text).map_err(|e| (RunFailure::InvalidResponse, e.to_string()))?;
    if let Err(e) = inventory_import::save_snapshot(text, source) {
        log::warn!("could not save inventory snapshot: {e}");
    }
    inv.source = Some(source);
    inv.fetched_at = Some(Utc::now());
    log::info!("inventory read ({source:?}) in {:.1}s", started.elapsed().as_secs_f32());
    Ok(inv)
}

/// Delay before the next scheduled run.
pub fn next_delay(result: Result<(), RunFailure>, interval: Duration) -> Duration {
    match result {
        Err(f) if f.retries_fast() => HELPER_LOCAL_FAILURE_RETRY.min(interval),
        _ => interval,
    }
}

/// Whether Warframe is running (its process exists, logged in or not): here,
/// or with `server` (`<host>:<port>`) where that wf-api server runs, by its
/// `/health`.
pub fn game_running(server: Option<&str>) -> bool {
    match server {
        None => wf_api::game_pid().is_some(),
        Some(addr) => server_game_running(addr),
    }
}

/// The server answers one request at a time, so `/health` can time out while it
/// scans memory for `/inventory`: an unanswered check keeps the last answer
/// rather than reporting the game closed.
fn server_game_running(addr: &str) -> bool {
    static LAST: AtomicBool = AtomicBool::new(false);
    const TIMEOUT: Duration = Duration::from_secs(2);
    let answer = server_url(addr, "health").and_then(|url| {
        let response = http::client().get(url).timeout(TIMEOUT).send().ok()?.error_for_status().ok()?;
        response.json::<serde_json::Value>().ok()?["game_running"].as_bool()
    });
    match answer {
        Some(running) => {
            LAST.store(running, Ordering::Relaxed);
            running
        }
        None => LAST.load(Ordering::Relaxed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_policy() {
        let ten = Duration::from_secs(600);
        assert_eq!(next_delay(Ok(()), ten), ten);
        assert_eq!(next_delay(Err(RunFailure::GameNotRunning), ten), HELPER_LOCAL_FAILURE_RETRY);
        assert_eq!(next_delay(Err(RunFailure::TokenNotFound), ten), ten);
    }

    #[test]
    fn token_classification() {
        assert_eq!(RunFailure::from_error(&ApiError::TokenNotFound, true), RunFailure::TokenNotFound);
        assert_eq!(RunFailure::from_error(&ApiError::TokenNotFound, false), RunFailure::NotLoggedIn);
    }

    #[test]
    fn server_errors_map_by_exit_code() {
        assert_eq!(server_error(r#"{"error":"Warframe is not running","code":1}"#, true).0, RunFailure::GameNotRunning);
        assert_eq!(server_error(r#"{"error":"x","code":3}"#, false).0, RunFailure::NotLoggedIn);
        assert_eq!(server_error(r#"{"error":"x","code":3}"#, true).0, RunFailure::TokenNotFound);
        let (failure, message) = server_error(r#"{"error":"Host header must name ...","code":0}"#, true);
        assert_eq!((failure, message.as_str()), (RunFailure::Server, "Host header must name ..."));
        assert_eq!(server_error("<html>", true), (RunFailure::Server, "<html>".to_string()));
    }

    #[test]
    fn server_addresses() {
        assert!(server_addr_valid("127.0.0.1:8742"));
        assert!(server_addr_valid(" localhost:8742 "));
        assert!(server_addr_valid("[::1]:8742"));
        assert!(!server_addr_valid("127.0.0.1"));
        assert!(!server_addr_valid(":8742"));
        assert!(!server_addr_valid("127.0.0.1:0"));
        assert!(!server_addr_valid("127.0.0.1:99999"));
        assert!(!server_addr_valid("http://127.0.0.1:8742"));
    }
}
