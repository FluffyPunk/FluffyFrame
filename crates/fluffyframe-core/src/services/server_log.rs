//! The game's log lines as it writes them, from a wf-api server's `/log`
//! (`wf-api-rust serve`, run in the game's Wine prefix: how the game is read
//! on macOS, where it runs in CrossOver or Whisky). The server listens to the
//! game's `OutputDebugString` output, as `debug_output` does on Windows, while
//! EE.log reaches the disk in batches ~10 s late.
//!
//! `GET /log?after=N` answers `{"next", "missed", "lines"}` with only the
//! game's lines; `next` is the cursor for the following read.

use std::time::{Duration, Instant};

use serde::Deserialize;

use super::api_helper_runner::server_url;
use super::http;

/// The server answers one request at a time and can be busy reading the
/// inventory: a read that waits longer is skipped, not taken for the server gone.
const TIMEOUT: Duration = Duration::from_secs(2);
/// How long to leave an unavailable server (not running, older than `/log`,
/// or its capture off) before asking again.
const RETRY: Duration = Duration::from_secs(15);

#[derive(Deserialize)]
struct Page {
    next: u64,
    missed: bool,
    lines: Vec<String>,
}

enum Failure {
    /// No answer in time: try again at the next read.
    Busy,
    /// No `/log` there for now, and why.
    Down(String),
}

/// Following one server's `/log`.
pub struct ServerLog {
    addr: String,
    /// The `after` for the next read; `None` until the server has answered.
    cursor: Option<u64>,
    retry_at: Option<Instant>,
    /// Why the server was last unavailable, so each reason is logged once.
    error: Option<String>,
}

impl ServerLog {
    pub fn new(addr: String) -> Self {
        Self { addr, cursor: None, retry_at: None, error: None }
    }

    pub fn addr(&self) -> &str {
        &self.addr
    }

    /// Whether to read from it now (it isn't waiting out an unavailable spell).
    pub fn available(&self) -> bool {
        self.retry_at.is_none_or(|at| Instant::now() >= at)
    }

    /// The game's strings logged since the last read. The first answer only
    /// sets the cursor, as does one that `missed` lines (the server
    /// restarted): what the server held before is EE.log's to bring, and
    /// handing it on here would repeat events EE.log already gave.
    pub fn read(&mut self) -> Vec<String> {
        match fetch(&self.addr, self.cursor.unwrap_or(0)) {
            Ok(page) => {
                if self.cursor.is_none() {
                    log::info!("following the game's live log from the wf-api server at {}", self.addr);
                }
                self.retry_at = None;
                self.error = None;
                let fresh = self.cursor.is_some() && !page.missed;
                self.cursor = Some(page.next);
                if fresh { page.lines } else { Vec::new() }
            }
            Err(Failure::Busy) => Vec::new(),
            Err(Failure::Down(why)) => {
                if self.error.as_deref() != Some(why.as_str()) {
                    log::info!("no live game log from the wf-api server at {}: {why}", self.addr);
                }
                self.error = Some(why);
                self.cursor = None;
                self.retry_at = Some(Instant::now() + RETRY);
                Vec::new()
            }
        }
    }
}

fn fetch(addr: &str, after: u64) -> Result<Page, Failure> {
    let url = server_url(addr, &format!("log?after={after}"))
        .ok_or_else(|| Failure::Down(format!("not a <host>:<port> address: {addr}")))?;
    let failed = |e: reqwest::Error| if e.is_timeout() { Failure::Busy } else { Failure::Down(e.to_string()) };
    let response = http::client().get(url).timeout(TIMEOUT).send().map_err(failed)?;
    let status = response.status();
    if !status.is_success() {
        // 503 with the server's reason (a Linux build, DebugView listening…);
        // 404 from a server older than `/log`.
        let why = response.json::<serde_json::Value>().ok().and_then(|v| v["error"].as_str().map(str::to_string));
        return Err(Failure::Down(why.unwrap_or_else(|| status.to_string())));
    }
    response.json::<Page>().map_err(|e| if e.is_timeout() { Failure::Busy } else { Failure::Down(format!("unexpected /log answer: {e}")) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// A server answering each request with the next of `bodies` (status, JSON).
    fn serve(bodies: Vec<(&'static str, &'static str)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            for ((status, body), stream) in bodies.into_iter().zip(listener.incoming()) {
                let mut stream = stream.unwrap();
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let reply = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        addr
    }

    #[test]
    fn hands_on_only_lines_after_the_first_answer() {
        let addr = serve(vec![
            ("200 OK", r#"{"next":5,"missed":false,"lines":["old"]}"#),
            ("200 OK", r#"{"next":6,"missed":false,"lines":["12.3 Sys [Info]: new"]}"#),
            ("200 OK", r#"{"next":1,"missed":true,"lines":["after a restart"]}"#),
            ("200 OK", r#"{"next":2,"missed":false,"lines":["next"]}"#),
        ]);
        let mut log = ServerLog::new(addr);
        assert!(log.read().is_empty());
        assert_eq!(log.read(), ["12.3 Sys [Info]: new"]);
        assert!(log.read().is_empty());
        assert_eq!(log.read(), ["next"]);
        assert!(log.available());
    }

    #[test]
    fn an_unavailable_server_is_left_alone_for_a_while() {
        let addr = serve(vec![("503 Service Unavailable", r#"{"error":"capture is off","code":0}"#)]);
        let mut log = ServerLog::new(addr);
        assert!(log.read().is_empty());
        assert!(!log.available());
        assert_eq!(log.error.as_deref(), Some("capture is off"));
    }
}
