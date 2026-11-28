//! Linux: the game's window through X11.

use anyhow::{Context, Result, bail};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, ImageFormat, ImageOrder, MapState, Window};
use x11rb::rust_connection::RustConnection;

use super::Gray;

pub fn game_region(region: [f32; 4]) -> Result<Gray> {
    let (conn, screen) = crate::monitors::x11::connect()?;
    let root = conn.setup().roots[screen].root;
    let window = find_game(&conn, root)?.context("Warframe's window wasn't found (is it running through XWayland?)")?;
    let geometry = conn.get_geometry(window)?.reply()?;
    let (x, y, width, height) = super::pixels(region, geometry.width.into(), geometry.height.into());
    let image = conn
        .get_image(ImageFormat::Z_PIXMAP, window, x as i16, y as i16, width as u16, height as u16, !0)?
        .reply()
        .context("reading the game's window")?;
    let bits = conn.setup().pixmap_formats.iter().find(|f| f.depth == image.depth).map(|f| f.bits_per_pixel);
    if bits != Some(32) {
        bail!("unsupported window format: depth {}, {bits:?} bits a pixel", image.depth);
    }
    // 32 bits a pixel: blue, green, red, then padding (or the reverse).
    let colours = if conn.setup().image_byte_order == ImageOrder::LSB_FIRST { 0..3 } else { 1..4 };
    let pixels = image.data.as_chunks::<4>().0.iter().map(|p| p[colours.clone()].iter().copied().max().unwrap_or(0)).collect();
    Ok(Gray { width, height, pixels })
}

/// Warframe's window: the largest shown one named "Warframe" or of its
/// class, among the top-level windows and their children (where window
/// managers that frame windows put them).
fn find_game(conn: &RustConnection, root: Window) -> Result<Option<Window>> {
    let mut best: Option<(u32, Window)> = None;
    for top in conn.query_tree(root)?.reply()?.children {
        let children = conn.query_tree(top).ok().and_then(|c| c.reply().ok()).map(|r| r.children).unwrap_or_default();
        for window in std::iter::once(top).chain(children) {
            if !is_game(conn, window) {
                continue;
            }
            let Some(attributes) = conn.get_window_attributes(window).ok().and_then(|c| c.reply().ok()) else { continue };
            let Some(geometry) = conn.get_geometry(window).ok().and_then(|c| c.reply().ok()) else { continue };
            let area = u32::from(geometry.width) * u32::from(geometry.height);
            if attributes.map_state == MapState::VIEWABLE && best.is_none_or(|(a, _)| area > a) {
                best = Some((area, window));
            }
        }
    }
    Ok(best.map(|(_, w)| w))
}

fn is_game(conn: &RustConnection, window: Window) -> bool {
    let property = |atom: AtomEnum| {
        conn.get_property(false, window, atom, AtomEnum::STRING, 0, 64)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| String::from_utf8_lossy(&r.value).to_lowercase())
            .unwrap_or_default()
    };
    // Steam's Proton names the class after the app id; Wine after the exe.
    let class = property(AtomEnum::WM_CLASS);
    class.contains("steam_app_230410") || class.contains("warframe") || property(AtomEnum::WM_NAME) == "warframe"
}
