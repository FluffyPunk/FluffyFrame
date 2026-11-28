//! Windows: the game window's part of its monitor, through xcap.

use anyhow::{Context, Result};

use super::Gray;

pub fn game_region(region: [f32; 4]) -> Result<Gray> {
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
