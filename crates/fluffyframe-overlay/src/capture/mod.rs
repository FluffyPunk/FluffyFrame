//! Reading part of the game's window, for the relic reward reader: only the
//! region asked for is copied, in greyscale (each pixel's brightest channel,
//! so text in any UI theme colour stays bright).
//!
//! - Linux: the game's X11 window, in an X session or through XWayland under
//!   a Wayland compositor (where Proton runs games unless told otherwise).
//! - Windows, macOS: the game window's part of its monitor.

use anyhow::Result;

#[cfg(target_os = "linux")]
mod x11;
#[cfg(any(windows, target_os = "macos"))]
mod xcap;

/// A greyscale image, one byte a pixel, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gray {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// The game window's `region` (left, top, width, height: fractions of the
/// window).
pub fn game_region(region: [f32; 4]) -> Result<Gray> {
    #[cfg(target_os = "linux")]
    return x11::game_region(region);
    #[cfg(any(windows, target_os = "macos"))]
    return xcap::game_region(region);
    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    anyhow::bail!("reading the screen isn't supported here: {region:?}");
}

/// `region` (fractions) of a `width` × `height` window, in pixels, inside it.
#[cfg_attr(not(any(target_os = "linux", windows, target_os = "macos")), allow(dead_code))]
fn pixels(region: [f32; 4], width: u32, height: u32) -> (u32, u32, u32, u32) {
    let at = |f: f32, size: u32| ((f.clamp(0.0, 1.0) * size as f32) as u32).min(size);
    let (x, y) = (at(region[0], width), at(region[1], height));
    let (w, h) = (at(region[2], width).min(width - x), at(region[3], height).min(height - y));
    (x, y, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_stay_inside_the_window() {
        assert_eq!(pixels([0.15, 0.28, 0.70, 0.26], 1920, 1080), (288, 302, 1344, 280));
        assert_eq!(pixels([0.9, 0.9, 0.5, 0.5], 100, 100), (90, 90, 10, 10));
    }
}
