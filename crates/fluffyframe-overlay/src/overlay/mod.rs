//! A click-through panel drawn over the game, placed from a corner or edge of
//! a monitor ([`Anchor`]). It takes no focus and no input, and window managers don't place
//! it, so tiling ones leave the layout alone:
//!
//! - Wayland: a wlr-layer-shell surface on the overlay layer (Hyprland, Sway,
//!   KDE, river, niri, COSMIC…); above fullscreen windows.
//! - X11, and Wayland desktops without layer-shell (GNOME, through XWayland):
//!   an override-redirect window with an empty input shape.
//! - Windows: a layered, topmost, transparent tool window.
//! - macOS: a non-activating panel at the highest window level, above Wine's
//!   fullscreen game windows.
//!
//! Each kind of panel has its own [`Slot`], and each slot its own [`Layout`],
//! so a riven panel and a relic one can sit in different places at different
//! sizes. In edit mode ([`Overlay::set_editing`]) it takes the mouse instead:
//! drag it to move it, drag its bottom-right grip to resize it. The slot's
//! layout is reported back when a drag ends, for saving.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tiny_skia::Pixmap;

#[cfg(target_os = "macos")]
mod macos;
mod render;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "linux")]
mod x11;

pub use render::Fonts;

/// How often the platform's events are handled between commands.
const TICK: Duration = Duration::from_millis(16);
/// Sizes the panel can be scaled to.
pub const MIN_SCALE: f32 = 0.6;
pub const MAX_SCALE: f32 = 2.5;

/// What the overlay shows: a title and lines under it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Panel {
    pub title: String,
    pub lines: Vec<Line>,
}

/// An RGBA colour (straight alpha).
pub type Rgba = [u8; 4];

/// One line of a [`Panel`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// Plain text, wrapped to the panel's width.
    Text(String),
    /// A small uppercase section heading ("CURRENT"), then coloured badges.
    Heading { text: String, accent: bool, badges: Vec<Badge> },
    /// A riven stat on a green (buff) or red (curse) row.
    Stat(StatLine),
    /// A coloured label ("GOOD BUFFS") and chips, wrapped; highlighted chips
    /// stand out.
    Chips { label: String, good: bool, chips: Vec<(String, bool)> },
    /// Cards side by side, left to right (relic rewards). A panel holding
    /// them is as wide as they are, so it grows with each card found.
    Cards(Vec<Card>),
    /// A little space.
    Gap,
}

/// One card of [`Line::Cards`]: a small label over its name (two lines at
/// most) and coloured values under it ("14p", "45d") with badges at their
/// right ("V" vaulted…); the best one stands out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub label: String,
    pub name: String,
    pub values: Vec<(String, Rgba)>,
    pub markers: Vec<Badge>,
    pub best: bool,
}

impl Line {
    /// The line as plain text (for desktop notifications).
    pub fn plain(&self) -> String {
        match self {
            Line::Text(t) => t.clone(),
            Line::Heading { text, badges, .. } => {
                std::iter::once(text.as_str()).chain(badges.iter().map(|b| b.text.as_str())).collect::<Vec<_>>().join(" · ")
            }
            Line::Stat(s) => format!("{} {}", s.value, s.name),
            Line::Chips { label, chips, .. } => {
                format!("{label}: {}", chips.iter().map(|c| c.0.as_str()).collect::<Vec<_>>().join(", "))
            }
            Line::Cards(cards) => cards
                .iter()
                .map(|c| std::iter::once(c.name.as_str()).chain(c.values.iter().map(|v| v.0.as_str())).collect::<Vec<_>>().join(" · "))
                .collect::<Vec<_>>()
                .join("\n"),
            Line::Gap => String::new(),
        }
    }
}

impl From<String> for Line {
    fn from(text: String) -> Self {
        Line::Text(text)
    }
}

impl From<&str> for Line {
    fn from(text: &str) -> Self {
        Line::Text(text.to_string())
    }
}

/// Text on a coloured, rounded box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Badge {
    pub text: String,
    pub color: Rgba,
}

/// "● +184.8% Critical Chance  [A]  x1.07".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatLine {
    pub value: String,
    pub name: String,
    pub curse: bool,
    /// The quality dot's colour.
    pub dot: Rgba,
    /// Drawn in the "good" colour: a stat wanted on the weapon.
    pub highlight: bool,
    pub grade: Option<Badge>,
    /// The roll's quality as text, at the row's right end ("x1.07").
    pub quality: Option<String>,
}

/// The point of the monitor a panel is placed from, which is also the way
/// it grows when its content makes it bigger: it stays on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Anchor {
    /// `x` in from the right edge, `y` down from the top: a wider panel grows
    /// leftwards, a taller one downwards.
    #[default]
    TopRight,
    /// `x` right of the centre, `y` up from the bottom: a wider panel grows
    /// both ways from its centre, a taller one upwards.
    BottomCenter,
}

/// Where the panel sits and how big it is: its offset (logical pixels) from
/// the [`Anchor`], and its scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub anchor: Anchor,
    pub x: i32,
    pub y: i32,
    pub scale: f32,
}

impl Default for Layout {
    fn default() -> Self {
        Self { anchor: Anchor::TopRight, x: 32, y: 32, scale: 1.0 }
    }
}

impl Layout {
    /// The top-left corner of a `panel`-sized panel in a `monitor`-sized area.
    #[cfg_attr(not(any(target_os = "linux", windows, target_os = "macos")), allow(dead_code))]
    fn origin(&self, (mw, mh): (u32, u32), (w, h): (u32, u32)) -> (i32, i32) {
        let (mw, mh, w, h) = (mw as i32, mh as i32, w as i32, h as i32);
        match self.anchor {
            Anchor::TopRight => (mw - w - self.x, self.y),
            Anchor::BottomCenter => ((mw - w) / 2 + self.x, mh - h - self.y),
        }
    }

    /// The offset with the panel moved `(dx, dy)` on screen from `from`.
    fn moved(&self, (x, y): (i32, i32), (dx, dy): (i32, i32)) -> (i32, i32) {
        match self.anchor {
            Anchor::TopRight => (x - dx, y + dy),
            Anchor::BottomCenter => (x + dx, y - dy),
        }
    }
}

/// Names the kind of panel shown ("riven", "relic"…): its layout is the
/// slot's. A slot without one gets [`Layout::default`].
pub type Slot = &'static str;

enum Cmd {
    Show { slot: Slot, monitor: Option<String>, panel: Panel, hide_after: Option<Duration> },
    Hide,
    SetLayout(Slot, Layout),
    /// Edit mode for a slot, with a panel to place when nothing of that slot
    /// is shown; `None` ends it.
    Edit(Option<(Slot, Panel)>),
}

/// Handle to the overlay thread; dropping it closes the overlay.
pub struct Overlay {
    tx: Sender<Cmd>,
    editing: Arc<AtomicBool>,
}

impl Overlay {
    /// Starts the overlay thread. `fonts` are tried in order per character;
    /// `on_layout` gets a slot's layout after the user moves or resizes its panel.
    pub fn start(fonts: Vec<&'static [u8]>, layouts: HashMap<Slot, Layout>, on_layout: impl Fn(Slot, Layout) + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        let editing = Arc::new(AtomicBool::new(false));
        let thread_editing = editing.clone();
        let spawned = std::thread::Builder::new()
            .name("overlay".into())
            .spawn(move || run(&Fonts::new(&fonts), &rx, layouts, &on_layout, &thread_editing));
        if let Err(e) = spawned {
            log::warn!("overlay thread: {e}");
        }
        Self { tx, editing }
    }

    /// Shows `panel` at `slot`'s layout on the monitor named `monitor` (or the
    /// first one).
    pub fn show(&self, slot: Slot, monitor: Option<&str>, panel: Panel) {
        let _ = self.tx.send(Cmd::Show { slot, monitor: monitor.map(str::to_string), panel, hide_after: None });
    }

    /// Shows `panel` like [`show`](Self::show), hidden again after `duration`
    /// unless something else is shown first.
    pub fn show_for(&self, slot: Slot, monitor: Option<&str>, panel: Panel, duration: Duration) {
        let _ = self.tx.send(Cmd::Show { slot, monitor: monitor.map(str::to_string), panel, hide_after: Some(duration) });
    }

    pub fn hide(&self) {
        let _ = self.tx.send(Cmd::Hide);
    }

    pub fn set_layout(&self, slot: Slot, layout: Layout) {
        let _ = self.tx.send(Cmd::SetLayout(slot, layout));
    }

    /// Unlocks moving and resizing `slot`'s panel (`Some`: with the panel to
    /// place when nothing of that slot is shown), or locks it again (`None`).
    pub fn set_editing(&self, sample: Option<(Slot, Panel)>) {
        self.editing.store(sample.is_some(), Ordering::Relaxed);
        let _ = self.tx.send(Cmd::Edit(sample));
    }

    pub fn editing(&self) -> bool {
        self.editing.load(Ordering::Relaxed)
    }
}

/// Pointer input on the panel in edit mode. `at` is in a frame that doesn't
/// move with the panel (the screen, or a surface covering the output): a drag
/// is the pointer's travel since the press in that frame, so events arriving
/// several at a time can't add up to more than the pointer moved.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pointer {
    /// `local`: where on the panel (for the resize grip).
    Press { local: (f64, f64), at: (f64, f64) },
    Motion { at: (f64, f64) },
    Release,
}

/// A platform's way of putting pixels on screen.
trait Backend {
    /// Shows `pixels` (premultiplied RGBA) on `monitor`, placed by `layout`.
    fn show(&mut self, monitor: Option<&str>, pixels: &Pixmap, layout: Layout) -> anyhow::Result<()>;
    fn hide(&mut self);
    /// Takes the mouse (edit mode), or lets clicks through.
    fn set_interactive(&mut self, on: bool) -> anyhow::Result<()>;
    /// Handles pending platform events (redraws, configure…), returning the
    /// pointer input on the panel.
    fn pump(&mut self) -> anyhow::Result<Vec<Pointer>>;
}

fn backend() -> anyhow::Result<Box<dyn Backend>> {
    #[cfg(target_os = "linux")]
    {
        use crate::monitors::{Session, session};
        if session() == Session::Wayland {
            match wayland::LayerOverlay::new() {
                Ok(b) => return Ok(Box::new(b)),
                Err(e) => log::info!("no layer-shell overlay ({e:#}); trying X11"),
            }
        }
        if std::env::var_os("DISPLAY").is_some() {
            return Ok(Box::new(x11::X11Overlay::new()?));
        }
        anyhow::bail!("no display for the overlay")
    }
    #[cfg(windows)]
    {
        Ok(Box::new(windows::WinOverlay::new()?))
    }
    #[cfg(target_os = "macos")]
    {
        Ok(Box::new(macos::MacOverlay::new()?))
    }
    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    {
        anyhow::bail!("the overlay is not supported on this platform")
    }
}

/// A drag in progress, from where the pointer went down.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    /// From the press: where the pointer was and the panel's offset.
    Move { at: (f64, f64), offset: (i32, i32) },
    Resize { from: f64, width: f64, scale: f32, x: i32 },
}

/// The overlay thread's state: what to show, where, and edit mode.
struct Shown<'a> {
    fonts: &'a Fonts,
    layouts: HashMap<Slot, Layout>,
    monitor: Option<String>,
    panel: Option<(Slot, Panel)>,
    hide_at: Option<Instant>,
    /// In edit mode, the slot being placed and its panel for when nothing of
    /// that slot is shown.
    sample: Option<(Slot, Panel)>,
    drag: Option<Drag>,
    /// The size last shown.
    size: (u32, u32),
}

impl Shown<'_> {
    fn editing(&self) -> bool {
        self.sample.is_some()
    }

    /// What should be on screen now: in edit mode, the edited slot's panel
    /// (the real one if it's shown, else the sample).
    fn current(&self) -> Option<&(Slot, Panel)> {
        match (&self.sample, &self.panel) {
            (Some((slot, _)), Some(shown)) if shown.0 == *slot => Some(shown),
            (Some(sample), _) => Some(sample),
            (None, shown) => shown.as_ref(),
        }
    }

    /// The layout of what's on screen.
    fn layout(&self) -> Layout {
        self.current().and_then(|(slot, _)| self.layouts.get(slot)).copied().unwrap_or_default()
    }

    fn set_layout(&mut self, layout: Layout) {
        if let Some(&(slot, _)) = self.current() {
            self.layouts.insert(slot, layout);
        }
    }

    /// What should be on screen now, drawn at its slot's scale.
    fn pixels(&self) -> Option<Pixmap> {
        let (_, panel) = self.current()?;
        render::render(panel, self.fonts, self.layout().scale, self.editing())
    }

    /// Draws what should be on screen now, or hides the overlay.
    fn redraw(&mut self, backend: &mut dyn Backend) {
        match self.pixels() {
            Some(pixels) => self.present(backend, &pixels),
            None => backend.hide(),
        }
    }

    fn present(&mut self, backend: &mut dyn Backend, pixels: &Pixmap) {
        self.size = (pixels.width(), pixels.height());
        if let Err(e) = backend.show(self.monitor.as_deref(), pixels, self.layout()) {
            log::warn!("overlay: {e:#}");
        }
    }

    /// Applies pointer input; true when a drag ended (the layout is final).
    fn pointer(&mut self, input: Pointer, backend: &mut dyn Backend) -> bool {
        let mut layout = self.layout();
        match (input, self.drag) {
            (Pointer::Press { local: (x, y), at }, _) => {
                let width = f64::from(self.size.0);
                let grip = f64::from(render::grip(layout.scale));
                self.drag = Some(if x >= width - grip && y >= f64::from(self.size.1) - grip {
                    Drag::Resize { from: at.0, width, scale: layout.scale, x: layout.x }
                } else {
                    Drag::Move { at, offset: (layout.x, layout.y) }
                });
            }
            (Pointer::Motion { at: (x, y) }, Some(Drag::Move { at: (x0, y0), offset })) => {
                // Where the panel was at the press, plus the pointer's travel.
                let place = layout.moved(offset, ((x - x0).round() as i32, (y - y0).round() as i32));
                if place != (layout.x, layout.y) {
                    (layout.x, layout.y) = place;
                    self.set_layout(layout);
                    self.redraw(backend);
                }
            }
            (Pointer::Motion { at: (x, _) }, Some(Drag::Resize { from, width, scale, x: x0 })) => {
                // The grip follows the pointer: a panel placed from its right
                // edge grows by as much as it moved with its left edge put; a
                // centred one grows on both sides, so by twice that.
                let grows = match layout.anchor {
                    Anchor::TopRight => 1.0,
                    Anchor::BottomCenter => 2.0,
                };
                let wanted = (width + (x - from) * grows).max(1.0);
                let next = (scale * (wanted / width) as f32).clamp(MIN_SCALE, MAX_SCALE);
                if (next - layout.scale).abs() > 0.005 {
                    layout.scale = next;
                    self.set_layout(layout);
                    if let Some(pixels) = self.pixels() {
                        if layout.anchor == Anchor::TopRight {
                            layout.x = x0 - (f64::from(pixels.width()) - width).round() as i32;
                            self.set_layout(layout);
                        }
                        self.present(backend, &pixels);
                    }
                }
            }
            (Pointer::Release, Some(_)) => {
                self.drag = None;
                return true;
            }
            _ => {}
        }
        false
    }
}

fn run(fonts: &Fonts, rx: &Receiver<Cmd>, layouts: HashMap<Slot, Layout>, on_layout: &dyn Fn(Slot, Layout), editing: &AtomicBool) {
    let mut backend = match backend() {
        Ok(b) => b,
        Err(e) => {
            log::warn!("overlay unavailable: {e:#}");
            editing.store(false, Ordering::Relaxed);
            // Keep draining so senders never notice.
            while rx.recv().is_ok() {}
            return;
        }
    };
    let mut shown = Shown { fonts, layouts, monitor: None, panel: None, hide_at: None, sample: None, drag: None, size: (0, 0) };
    loop {
        match rx.recv_timeout(TICK) {
            Ok(Cmd::Show { slot, monitor, panel, hide_after }) => {
                shown.hide_at = hide_after.map(|d| Instant::now() + d);
                shown.monitor = monitor;
                shown.panel = Some((slot, panel));
                shown.redraw(backend.as_mut());
            }
            Ok(Cmd::Hide) => {
                shown.hide_at = None;
                shown.panel = None;
                shown.redraw(backend.as_mut());
            }
            Ok(Cmd::SetLayout(slot, layout)) => {
                shown.layouts.insert(slot, layout);
                shown.redraw(backend.as_mut());
            }
            Ok(Cmd::Edit(sample)) => {
                // The slot that was being edited, when edit mode ends.
                let ended = sample.is_none().then(|| shown.sample.as_ref().map(|(slot, _)| *slot)).flatten();
                shown.sample = sample;
                shown.drag = None;
                if let Err(e) = backend.set_interactive(shown.editing()) {
                    log::warn!("overlay edit mode: {e:#}");
                }
                shown.redraw(backend.as_mut());
                if let Some(slot) = ended {
                    on_layout(slot, shown.layouts.get(slot).copied().unwrap_or_default());
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if shown.hide_at.is_some_and(|t| Instant::now() >= t) {
            shown.hide_at = None;
            shown.panel = None;
            shown.redraw(backend.as_mut());
        }
        match backend.pump() {
            Ok(inputs) => {
                // Only the latest position of a run of motion is drawn.
                let last_motion = |i: usize| matches!(inputs.get(i + 1), Some(Pointer::Motion { .. }));
                let inputs: Vec<Pointer> =
                    inputs.iter().enumerate().filter(|(i, p)| !(matches!(p, Pointer::Motion { .. }) && last_motion(*i))).map(|(_, p)| *p).collect();
                for input in inputs {
                    if shown.editing() && shown.pointer(input, backend.as_mut())
                        && let Some(&(slot, _)) = shown.current()
                    {
                        on_layout(slot, shown.layout());
                    }
                }
            }
            Err(e) => {
                log::warn!("overlay stopped: {e:#}");
                editing.store(false, Ordering::Relaxed);
                while rx.recv().is_ok() {}
                return;
            }
        }
    }
    backend.hide();
}

/// Top-left corner, in desktop coordinates, of a `size` panel placed on
/// `monitor` by `layout`.
#[cfg_attr(not(any(target_os = "linux", windows, target_os = "macos")), allow(dead_code))]
fn corner(monitor: &crate::Monitor, size: (u32, u32), layout: Layout) -> (i32, i32) {
    let (x, y) = layout.origin((monitor.width, monitor.height), size);
    (monitor.x + x, monitor.y + y)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records what was shown where, like a screen would.
    #[derive(Default)]
    struct Screen {
        shown: Option<(u32, i32, i32)>,
    }

    impl Backend for Screen {
        fn show(&mut self, _: Option<&str>, pixels: &Pixmap, layout: Layout) -> anyhow::Result<()> {
            self.shown = Some((pixels.width(), layout.x, layout.y));
            Ok(())
        }
        fn hide(&mut self) {
            self.shown = None;
        }
        fn set_interactive(&mut self, _: bool) -> anyhow::Result<()> {
            Ok(())
        }
        fn pump(&mut self) -> anyhow::Result<Vec<Pointer>> {
            Ok(Vec::new())
        }
    }

    fn editing(fonts: &Fonts) -> Shown<'_> {
        let sample = Panel { title: "Riven".into(), lines: vec!["a line of text".into()] };
        Shown { fonts, layouts: HashMap::new(), monitor: None, panel: None, hide_at: None, sample: Some(("riven", sample)), drag: None, size: (0, 0) }
    }

    #[test]
    fn dragging_moves_the_panel() {
        let fonts = Fonts::new(&[]);
        let (mut screen, mut shown) = (Screen::default(), editing(&fonts));
        shown.redraw(&mut screen);
        assert!(!shown.pointer(Pointer::Press { local: (20.0, 10.0), at: (500.0, 300.0) }, &mut screen));
        // 30 px right and 5 down: 30 px closer to the right edge.
        shown.pointer(Pointer::Motion { at: (530.0, 305.0) }, &mut screen);
        assert_eq!((shown.layout().x, shown.layout().y), (2, 37));
        assert_eq!(screen.shown.map(|s| (s.1, s.2)), Some((2, 37)));
        // Events that arrive together don't add up: each is the travel since the press.
        shown.pointer(Pointer::Motion { at: (540.0, 305.0) }, &mut screen);
        shown.pointer(Pointer::Motion { at: (550.0, 305.0) }, &mut screen);
        assert_eq!((shown.layout().x, shown.layout().y), (-18, 37));
        assert!(shown.pointer(Pointer::Release, &mut screen));
    }

    #[test]
    fn dragging_the_grip_resizes_and_keeps_the_left_edge() {
        let fonts = Fonts::new(&[]);
        let (mut screen, mut shown) = (Screen::default(), editing(&fonts));
        shown.redraw(&mut screen);
        let (w, h) = (f64::from(shown.size.0), f64::from(shown.size.1));
        let left = -(w as i32) - shown.layout().x;
        shown.pointer(Pointer::Press { local: (w - 2.0, h - 2.0), at: (w - 2.0, h - 2.0) }, &mut screen);
        assert!(matches!(shown.drag, Some(Drag::Resize { .. })));
        shown.pointer(Pointer::Motion { at: (w * 1.5 - 2.0, h) }, &mut screen);
        assert!((shown.layout().scale - 1.5).abs() < 0.05, "{}", shown.layout().scale);
        // The left edge (monitor width − panel width − right) didn't move.
        assert_eq!(-(shown.size.0 as i32) - shown.layout().x, left);
        // Never past the limits.
        shown.pointer(Pointer::Motion { at: (w * 10.0, h) }, &mut screen);
        assert_eq!(shown.layout().scale, MAX_SCALE);
    }

    #[test]
    fn locked_panels_ignore_the_pointer_and_hide_when_empty() {
        let fonts = Fonts::new(&[]);
        let (mut screen, mut shown) = (Screen::default(), editing(&fonts));
        shown.redraw(&mut screen);
        assert!(screen.shown.is_some());
        shown.sample = None;
        shown.redraw(&mut screen);
        assert!(screen.shown.is_none(), "nothing to show once edit mode ends");
    }

    #[test]
    fn each_slot_keeps_its_own_layout() {
        let fonts = Fonts::new(&[]);
        let (mut screen, mut shown) = (Screen::default(), editing(&fonts));
        // A relic panel is up while the riven slot is edited: the riven sample is the one placed.
        shown.panel = Some(("relic", Panel { title: "Relic".into(), lines: vec![] }));
        shown.redraw(&mut screen);
        shown.pointer(Pointer::Press { local: (20.0, 10.0), at: (500.0, 300.0) }, &mut screen);
        shown.pointer(Pointer::Motion { at: (530.0, 305.0) }, &mut screen);
        assert!(shown.pointer(Pointer::Release, &mut screen));
        assert_eq!(shown.layouts.get("riven").map(|l| (l.x, l.y)), Some((2, 37)));
        assert_eq!(shown.layouts.get("relic"), None);
        // Locked again, the relic panel shows at its own (default) place.
        shown.sample = None;
        shown.redraw(&mut screen);
        assert_eq!(screen.shown.map(|s| (s.1, s.2)), Some((32, 32)));
    }

    #[test]
    fn bottom_centred_panels_grow_from_their_centre() {
        let layout = Layout { anchor: Anchor::BottomCenter, x: 0, y: 100, scale: 1.0 };
        // On a 1920×1080 monitor: centred, 100 px above the bottom.
        assert_eq!(layout.origin((1920, 1080), (400, 80)), (760, 900));
        // Twice as wide: still centred, so half the growth on each side.
        assert_eq!(layout.origin((1920, 1080), (800, 80)), (560, 900));
        // Moving it right and up moves the offset the same way.
        assert_eq!(layout.moved((0, 100), (30, -20)), (30, 120));
        let top_right = Layout::default();
        assert_eq!(top_right.origin((1920, 1080), (400, 80)), (1920 - 400 - 32, 32));
        assert_eq!(top_right.moved((32, 32), (30, -20)), (2, 12));
    }
}
