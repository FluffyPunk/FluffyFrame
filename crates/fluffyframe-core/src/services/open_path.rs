//! Opens a local folder in the system file manager (original: Electron's `shell.openPath`).
//! A `file://` URL through egui's `open_url` goes to the web browser on Linux, so the
//! platform's own opener is called directly.

use std::path::Path;
use std::process::Command;

pub fn open(path: &Path) {
    #[cfg(windows)]
    let mut cmd = Command::new("explorer");
    #[cfg(target_os = "macos")]
    let mut cmd = Command::new("open");
    #[cfg(not(any(windows, target_os = "macos")))]
    let mut cmd = Command::new("xdg-open");
    match cmd.arg(path).spawn() {
        // Waited on a thread so the child is reaped without blocking the UI.
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(e) => log::warn!("could not open {}: {e}", path.display()),
    }
}
