//! Windows and macOS: the game window's part of its monitor, through xcap.
//!
//! On macOS the coordinates are points and the image comes back in the
//! display's pixels (twice as many on Retina screens); the region is in
//! fractions of the window, so either reads the same text. The game runs in
//! Wine (CrossOver, Whisky…), whose Mac driver titles the window as Windows does.

use anyhow::{Context, Result};

use super::Gray;

pub fn game_region(region: [f32; 4]) -> Result<Gray> {
    #[cfg(target_os = "macos")]
    screen_recording_allowed()?;
    let window = xcap::Window::all()?
        .into_iter()
        .filter(|w| w.title().is_ok_and(|t| t == "Warframe") && !w.is_minimized().unwrap_or(true))
        .max_by_key(|w| u64::from(w.width().unwrap_or(0)) * u64::from(w.height().unwrap_or(0)))
        .context("Warframe's window wasn't found")?;
    let monitor = window.current_monitor()?;
    let (x, y, width, height) = super::pixels(region, window.width()?, window.height()?);
    // The region in the monitor's coordinates, kept on it.
    let left = (window.x()? - monitor.x()?).max(0) as u32 + x;
    let top = (window.y()? - monitor.y()?).max(0) as u32 + y;
    let width = width.min(monitor.width()?.saturating_sub(left));
    let height = height.min(monitor.height()?.saturating_sub(top));
    let image = monitor.capture_region(left, top, width, height)?;
    let pixels = image.as_raw().as_chunks::<4>().0.iter().map(|p| p[0].max(p[1]).max(p[2])).collect();
    Ok(Gray { width: image.width(), height: image.height(), pixels })
}

/// Without Screen Recording access macOS hides other apps' window titles and
/// captures only the desktop, so the game would look absent. The first
/// refusal asks for access (macOS shows its prompt once; a grant applies
/// after the app restarts).
#[cfg(target_os = "macos")]
fn screen_recording_allowed() -> Result<()> {
    use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
    use std::sync::Once;

    if CGPreflightScreenCaptureAccess() {
        return Ok(());
    }
    static ASK: Once = Once::new();
    ASK.call_once(|| {
        CGRequestScreenCaptureAccess();
    });
    anyhow::bail!(
        "reading the reward screen needs Screen Recording access: allow FluffyFrame in System Settings → Privacy & Security → Screen Recording, then restart it"
    )
}
