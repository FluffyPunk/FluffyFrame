//! One FluffyFrame per data directory: two would overwrite each other's settings and caches. The
//! first instance holds an OS lock on a file there for its lifetime, and listens on a loopback port
//! whose number it writes next to it. A later launch finds the lock taken, asks the running one
//! through that port to show its window (as the tray's Show does, so a window hidden or closed to
//! the background comes back too), and exits.
//!
//! Locking by folder rather than by executable path also covers a second copy of the app (an
//! installed package and a loose binary) sharing the same data. The OS drops the lock with the
//! process, so a crash leaves nothing stale behind.

use std::fs::{File, TryLockError};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use fluffyframe_core::config::{app_meta, paths, settings::Settings};
use fluffyframe_core::services::{atomic_file, notifications};

use crate::i18n;
use crate::ipc::{Emitter, Event};
use crate::tray;

/// What a later launch sends. Anything else reaching the port is ignored.
const REQUEST: &[u8] = b"show";

/// The claim on the data directory, held until `main` returns.
pub struct Instance {
    _lock: File,
}

impl Drop for Instance {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(port_file());
    }
}

/// Claims the data directory, or `Ok(None)` when another instance holds it.
pub fn claim() -> io::Result<Option<Instance>> {
    let file = File::options().create(true).write(true).truncate(false).open(paths::user_file("instance.lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(Instance { _lock: file })),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

fn port_file() -> PathBuf {
    paths::user_file("instance.port")
}

/// Answers later launches for the rest of the process. Loopback TCP, because it works the same on
/// every platform with std alone; its only effect is showing the window.
pub fn listen(emitter: Emitter) {
    let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) {
        Ok(listener) => listener,
        Err(e) => return log::warn!("instance listener: {e}"),
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    if let Err(e) = atomic_file::write(&port_file(), port.to_string().as_bytes()) {
        return log::warn!("instance port file: {e}");
    }
    let spawned = std::thread::Builder::new().name("instance".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            if is_request(stream) {
                log::info!("another launch asked for the window");
                emitter.emit(Event::Tray(tray::Action::Show));
            }
        }
    });
    if let Err(e) = spawned {
        log::warn!("instance listener thread: {e}");
    }
}

fn is_request(mut stream: TcpStream) -> bool {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
    let mut buf = [0; REQUEST.len()];
    stream.read_exact(&mut buf).is_ok() && buf == REQUEST
}

/// From a later launch: brings the running instance's window to the front, or, when it can't be
/// reached, tells the user it is running. It may still be starting up, before it listens (or
/// with a port file left by an earlier run), so the request is tried for a few seconds.
pub fn show_running() {
    allow_foreground();
    let deadline = Instant::now() + Duration::from_secs(3);
    while let Err(e) = send_show() {
        if Instant::now() >= deadline {
            eprintln!("{} is already running, and didn't answer: {e}", app_meta::APP_NAME);
            i18n::set_locale(&Settings::load().language);
            notifications::show(app_meta::APP_NAME, i18n::tr("FluffyFrame is already running"));
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn send_show() -> io::Result<()> {
    let port: u16 = std::fs::read_to_string(port_file())?.trim().parse().map_err(io::Error::other)?;
    let mut stream = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), Duration::from_millis(500))?;
    stream.write_all(REQUEST)
}

/// Windows lets only the process the user last acted in take the foreground: this launch, which
/// passes that on, so the running instance's window comes to the front instead of just flashing
/// in the taskbar.
#[cfg(windows)]
fn allow_foreground() {
    const ASFW_ANY: u32 = u32::MAX;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn AllowSetForegroundWindow(process_id: u32) -> i32;
    }
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

#[cfg(not(windows))]
fn allow_foreground() {}
