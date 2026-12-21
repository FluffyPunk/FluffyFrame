//! Tray icon that keeps the app reachable with its window closed (`Settings::keep_in_background`).
//! A click on it shows the window; its menu shows it or quits. Clicks and menu picks arrive on
//! threads of tray-icon's, so they are sent on as `Event::Tray` through the backend's emitter,
//! which reaches the app shell with or without a window.

use std::sync::{Arc, Once};

use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::i18n::tr;
use crate::ipc::{Emitter, Event};
use fluffyframe_core::config::app_meta;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Show,
    Quit,
}

const SHOW: &str = "show";
const QUIT: &str = "quit";

pub struct Tray {
    _icon: TrayIcon,
    /// The interface language its menu is in: a new language builds it again.
    pub language: String,
}

impl Tray {
    /// On macOS this must run on the main thread once the event loop runs (from `App::logic`).
    pub fn new(emitter: &Emitter, language: &str) -> anyhow::Result<Self> {
        forward_events(emitter);
        let menu = Menu::with_items(&[
            &MenuItem::with_id(SHOW, tr("Show FluffyFrame"), true, None),
            &MenuItem::with_id(QUIT, tr("Quit"), true, None),
        ])?;
        let icon = TrayIconBuilder::new()
            .with_icon(icon()?)
            .with_tooltip(app_meta::APP_NAME)
            .with_menu(Box::new(menu))
            // Left click shows the window; the menu is on the right button.
            .with_menu_on_left_click(false)
            .build()?;
        Ok(Self { _icon: icon, language: language.to_owned() })
    }
}

/// The `keep_in_background` checkbox and what it does, in the setup wizard and Settings.
pub fn setting_ui(ui: &mut egui::Ui, keep: &mut bool) {
    ui.checkbox(keep, tr("Keep running in the tray when closed"));
    let note = |ui: &mut egui::Ui, text: &str| ui.label(egui::RichText::new(text).size(11.5).color(crate::theme::TEXT_MUTED()));
    note(ui, tr("Hotkeys, the overlay and notifications keep working with the window closed. Quit from the tray icon's menu."));
    #[cfg(target_os = "linux")]
    note(ui, tr("Needs a desktop with a system tray: on GNOME, the AppIndicator extension."));
}

/// tray-icon's event handlers are process-wide and the click one can be set only once; the
/// emitter lives as long as the process, so they are set on the first tray built.
fn forward_events(emitter: &Emitter) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let clicks = emitter.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                clicks.emit(Event::Tray(Action::Show));
            }
        }));
        let picks = emitter.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let action = match event.id.as_ref() {
                SHOW => Action::Show,
                QUIT => Action::Quit,
                _ => return,
            };
            picks.emit(Event::Tray(action));
        })));
    });
}

/// The app icon at a size trays draw well (they scale it down from there).
fn icon() -> anyhow::Result<Icon> {
    let image = image::load_from_memory(crate::assets::APP_ICON)?.resize(64, 64, image::imageops::FilterType::Lanczos3).into_rgba8();
    let (width, height) = image.dimensions();
    Ok(Icon::from_rgba(image.into_raw(), width, height)?)
}
