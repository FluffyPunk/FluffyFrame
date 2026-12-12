//! macOS: the screens AppKit lists, in the desktop coordinates the other
//! platforms use (points, y down from the primary screen's top). AppKit is
//! only used on the main thread, so the list is read there.

use anyhow::Result;
use dispatch2::run_on_main;
use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;

use crate::Monitor;

pub fn monitors() -> Result<Vec<Monitor>> {
    Ok(run_on_main(|mtm| {
        let top = primary_top(mtm);
        let mut out = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for screen in NSScreen::screens(mtm) {
            let frame = screen.frame();
            // Two screens of the same model share a name: number the later ones,
            // so settings can tell them apart.
            let model = screen.localizedName().to_string();
            let same = seen.iter().filter(|m| **m == model).count();
            let name = if same == 0 { model.clone() } else { format!("{model} #{}", same + 1) };
            seen.push(model);
            out.push(Monitor {
                name,
                x: frame.origin.x.round() as i32,
                y: (top - frame.origin.y - frame.size.height).round() as i32,
                width: frame.size.width.round() as u32,
                height: frame.size.height.round() as u32,
            });
        }
        out
    }))
}

/// AppKit's y axis points up from the bottom of the primary screen (the one
/// with the menu bar, listed first): its height turns a top-down y into AppKit's.
pub(crate) fn primary_top(mtm: MainThreadMarker) -> f64 {
    NSScreen::screens(mtm).firstObject().map_or(0.0, |s| s.frame().size.height)
}
