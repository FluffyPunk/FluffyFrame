//! macOS: a borderless, transparent, non-activating panel that ignores the
//! mouse, at the highest window level. Wine's Mac driver (CrossOver, Whisky…)
//! lifts a fullscreen game window above the menu bar, and behind a captured
//! display shields it above every ordinary level, so a "floating" or
//! "topmost" window ends up under the game; the maximum level is above both.
//! The panel joins every Space, full-screen ones included, without taking
//! focus. In edit mode it takes the mouse; the button is polled, since the
//! panel's events arrive on the app's own event loop, not this thread.
//!
//! AppKit may only be used on the main thread (the app's event loop), so
//! every call goes there. The panel is left out of screen captures: the relic
//! reward reader reads the screen under it, and the panel can sit on the region read.

use anyhow::{Context, Result};
use dispatch2::{MainThreadBound, run_on_main};
use objc2::rc::Retained;
use objc2::{AllocAnyThread, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSEvent, NSImage, NSImageScaling, NSImageView, NSPanel, NSWindowCollectionBehavior,
    NSWindowSharingType, NSWindowStyleMask,
};
use objc2_core_foundation::{CFData, CFRetained};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo, CGWindowLevelForKey,
    CGWindowLevelKey,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use tiny_skia::Pixmap;

use super::{Backend, Layout, Pointer, corner};
use crate::monitors::macos::primary_top;

struct Window {
    panel: Retained<NSPanel>,
    view: Retained<NSImageView>,
}

pub struct MacOverlay {
    window: MainThreadBound<Window>,
    /// Where the panel was last placed (desktop coordinates, y down) and its
    /// size: pointer input is measured from it.
    frame: (f64, f64, f64, f64),
    shown: bool,
    interactive: bool,
    /// The left button was down at the last poll.
    pressed: bool,
    /// A press on the panel, until the button is let go.
    dragging: bool,
}

impl MacOverlay {
    pub fn new() -> Result<Self> {
        let window = run_on_main(|mtm| {
            let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1.0, 1.0));
            let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
                NSPanel::alloc(mtm),
                rect,
                NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                NSBackingStoreType::Buffered,
                false,
            );
            // SAFETY: the panel is kept (`Retained`) and only ordered out, never closed.
            unsafe { panel.setReleasedWhenClosed(false) };
            panel.setOpaque(false);
            panel.setBackgroundColor(Some(&NSColor::clearColor()));
            panel.setHasShadow(false);
            panel.setIgnoresMouseEvents(true);
            // Panels hide when their app is in the background, which is always here.
            panel.setHidesOnDeactivate(false);
            panel.setLevel(CGWindowLevelForKey(CGWindowLevelKey::MaximumWindowLevelKey) as isize);
            panel.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::FullScreenAuxiliary
                    | NSWindowCollectionBehavior::Stationary
                    | NSWindowCollectionBehavior::IgnoresCycle,
            );
            panel.setSharingType(NSWindowSharingType::None);
            let view = NSImageView::initWithFrame(NSImageView::alloc(mtm), rect);
            view.setImageScaling(NSImageScaling::ScaleAxesIndependently);
            panel.setContentView(Some(&view));
            MainThreadBound::new(Window { panel, view }, mtm)
        });
        Ok(Self { window, frame: (0.0, 0.0, 0.0, 0.0), shown: false, interactive: false, pressed: false, dragging: false })
    }
}

impl Backend for MacOverlay {
    fn show(&mut self, monitor: Option<&str>, pixels: &Pixmap, layout: Layout) -> Result<()> {
        let monitors = crate::monitors::monitors()?;
        let target = crate::pick(&monitors, monitor).context("no monitor")?;
        let (w, h) = (pixels.width(), pixels.height());
        let (x, y) = corner(target, (w, h), layout);
        let frame = (f64::from(x), f64::from(y), f64::from(w), f64::from(h));
        let image = image(pixels).context("creating the overlay image")?;
        let window = &self.window;
        run_on_main(move |mtm| {
            let window = window.get(mtm);
            let size = NSSize::new(frame.2, frame.3);
            window.view.setImage(Some(&NSImage::initWithCGImage_size(NSImage::alloc(), &image, size)));
            let origin = NSPoint::new(frame.0, primary_top(mtm) - frame.1 - frame.3);
            window.panel.setFrame_display(NSRect::new(origin, size), true);
            window.panel.orderFrontRegardless();
        });
        self.frame = frame;
        self.shown = true;
        Ok(())
    }

    fn hide(&mut self) {
        self.window.get_on_main(|w| w.panel.orderOut(None));
        self.shown = false;
        self.dragging = false;
    }

    fn set_interactive(&mut self, on: bool) -> Result<()> {
        self.window.get_on_main(|w| w.panel.setIgnoresMouseEvents(!on));
        self.interactive = on;
        if !on {
            self.dragging = false;
        }
        Ok(())
    }

    fn pump(&mut self) -> Result<Vec<Pointer>> {
        if !self.interactive {
            return Ok(Vec::new());
        }
        let (down, at) = run_on_main(|mtm| {
            let p = NSEvent::mouseLocation();
            (NSEvent::pressedMouseButtons() & 1 != 0, (p.x, primary_top(mtm) - p.y))
        });
        let (x, y, w, h) = self.frame;
        let mut input = Vec::new();
        match (self.pressed, down) {
            (false, true) if self.shown && (x..x + w).contains(&at.0) && (y..y + h).contains(&at.1) => {
                self.dragging = true;
                input.push(Pointer::Press { local: (at.0 - x, at.1 - y), at });
            }
            (true, true) if self.dragging => input.push(Pointer::Motion { at }),
            (true, false) if self.dragging => {
                self.dragging = false;
                input.push(Pointer::Release);
            }
            _ => {}
        }
        self.pressed = down;
        Ok(input)
    }
}

impl Drop for MacOverlay {
    fn drop(&mut self) {
        self.window.get_on_main(|w| w.panel.orderOut(None));
    }
}

/// `pixels` (premultiplied RGBA, as tiny-skia draws them) as a CGImage.
fn image(pixels: &Pixmap) -> Option<CFRetained<CGImage>> {
    let (w, h) = (pixels.width() as usize, pixels.height() as usize);
    let data = CFData::from_bytes(pixels.data());
    let provider = CGDataProvider::with_cf_data(Some(&data))?;
    let space = CGColorSpace::new_device_rgb()?;
    // SAFETY: `decode` may be null; the provider holds w × h × 4 bytes.
    unsafe {
        CGImage::new(
            w,
            h,
            8,
            32,
            w * 4,
            Some(&space),
            CGBitmapInfo(CGImageAlphaInfo::PremultipliedLast.0),
            Some(&provider),
            std::ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}
