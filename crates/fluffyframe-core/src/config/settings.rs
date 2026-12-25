//! Persisted user settings (original: `stores/preferences.ts`, `config/runtime/*`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::paths;
use crate::services::atomic_file;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum InventorySource {
    /// Read from the running game with the built-in wf-api reader.
    Game,
    /// Read from a wf-api-rust `serve` endpoint ([`Settings::wf_api_server`]):
    /// for a game this app can't scan, e.g. in a Wine bottle on macOS or on another machine.
    Server,
    /// An `inventory.json` the user imported.
    ImportedJson,
    /// AlecaFrame's encrypted `lastData.dat` cache.
    AlecaFrame,
    /// Continue without inventory.
    #[default]
    None,
}

impl InventorySource {
    pub fn label(self) -> &'static str {
        match self {
            InventorySource::Game => "Read from the running game",
            InventorySource::Server => "Read from a wf-api server",
            InventorySource::ImportedJson => "Imported inventory JSON",
            InventorySource::AlecaFrame => "Imported AlecaFrame cache",
            InventorySource::None => "No inventory",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeChoice {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ValueScope {
    #[default]
    PrimePartsOnly,
    AllTradables,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub setup_complete: bool,
    pub inventory_source: InventorySource,
    /// `<host>:<port>` of the wf-api server, for [`InventorySource::Server`].
    pub wf_api_server: String,
    /// With [`InventorySource::Server`], also follow the game's live log lines
    /// from the server's `/log` (EE.log reaches the disk ~10 s late).
    pub wf_api_log: bool,
    /// Minutes between automatic game reads.
    pub helper_poll_minutes: u32,
    /// Overrides EE.log discovery.
    pub ee_log_path: Option<String>,
    pub theme: ThemeChoice,
    /// Original theme preset id ("default" = Orokin Gold, "midnight", "nord", …).
    pub theme_preset: String,
    /// "sharp" | "soft" | "round"
    pub corner_style: String,
    /// Interface language code ("en", "uk").
    pub language: String,
    /// Inventory shows rows instead of cards.
    pub inventory_rows: bool,
    /// Unveiled rivens as small cards instead of the riven card art.
    pub riven_compact: bool,
    /// The "check riven" hotkey ("Ctrl+Alt+R"). On Wayland the desktop owns
    /// the key: this is only the one asked for.
    pub riven_hotkey: String,
    /// The "review last trade" hotkey: a positive warframe.market review for
    /// the last trade's partner. On Wayland, like the riven one.
    pub review_hotkey: String,
    /// The in-game overlay (a riven cycle's rolls over the game).
    pub overlay_enabled: bool,
    /// Monitor the overlay goes on (None: Wayland compositors pick the focused
    /// one; elsewhere the first).
    pub overlay_monitor: Option<String>,
    /// Where each kind of overlay panel sits and its size, as moved and
    /// resized in edit mode. A kind without one is at the default place.
    pub overlay_layouts: BTreeMap<OverlayKind, OverlayLayout>,
    /// The one layout all panels shared before each kind had its own: read
    /// from old settings files and given to every kind on load.
    #[serde(rename = "overlay_layout", skip_serializing)]
    legacy_overlay_layout: Option<OverlayLayout>,
    /// Dailies/weeklies checklist: task id → reset timestamp it was ticked in.
    pub checklist: std::collections::BTreeMap<String, i64>,
    pub ui_scale: f32,
    pub landing_view: String,
    pub hidden_views: Vec<String>,
    /// Closing the window leaves the app running behind a tray icon (hotkeys,
    /// overlay, notifications and trackers keep working); the tray's menu quits.
    pub keep_in_background: bool,
    /// Show features the inventory says the account hasn't unlocked yet. Off,
    /// views cover them (see `services::unlocks`): what a new player can't play
    /// yet only clutters the app, and its names spoil quests.
    pub show_spoilers: bool,

    pub notify_whispers: bool,
    pub notify_trades: bool,
    pub notify_arbitrations: bool,
    /// The Runs view lists only arbitrations that were extracted from.
    pub runs_completed_only: bool,
    pub notify_fissures: bool,
    /// Arbitration nodes (`SolNode…`) that raise a notification when scheduled.
    pub arbi_favorites: Vec<String>,
    /// Planet cycles ("Earth", "Duviri", …) that notify when they change.
    pub cycle_alerts: Vec<String>,
    /// Also notify this many minutes before an alerted cycle changes (0: only on the change).
    pub cycle_alert_minutes: u32,
    /// Fissure rules: mission type labels that notify (Steel Path filter below).
    pub fissure_alert_missions: Vec<String>,
    pub fissure_alert_steel_path: bool,

    pub value_scope: ValueScope,
    pub value_min_plat: u32,
    /// Copies of each part kept back from "safe to sell".
    pub keep_spare_copies: u32,

    pub wfm_email: Option<String>,
    /// warframe.market status "In game" from logging in to Warframe until it
    /// closes (then put back), and "Invisible" when the app quits.
    pub wfm_auto_status: bool,
    /// Items given away in a trade come off the user's sell orders (an order
    /// that runs out is removed). Off by default: it changes listings unasked.
    pub wfm_orders_follow_trades: bool,
    /// The in-game name from EE.log, kept for when the game isn't running
    /// (Helminth invigorations are seeded with it).
    pub player_name: Option<String>,
}

/// The kinds of panel the overlay shows, each placed and sized on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum OverlayKind {
    #[default]
    Riven,
    Relic,
    Arbitration,
    ProfitTaker,
    Eidolon,
    /// Notices (trades, alerts) and the settings' test panel.
    Notice,
}

impl OverlayKind {
    pub const ALL: [OverlayKind; 6] = [Self::Riven, Self::Relic, Self::Arbitration, Self::ProfitTaker, Self::Eidolon, Self::Notice];

    /// A stable name, the overlay's slot for it.
    pub fn id(self) -> &'static str {
        match self {
            Self::Riven => "riven",
            Self::Relic => "relic",
            Self::Arbitration => "arbitration",
            Self::ProfitTaker => "profit-taker",
            Self::Eidolon => "eidolon",
            Self::Notice => "notice",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.id() == id)
    }

    /// Placed from the monitor's bottom centre (growing both ways as cards are
    /// found, like the game's reward row), rather than its top-right corner.
    pub fn bottom_centre(self) -> bool {
        self == Self::Relic
    }

    /// Where the panel goes until it's moved: bottom centre, clear of the
    /// HUD, or the top-right corner.
    pub fn default_layout(self) -> OverlayLayout {
        if self.bottom_centre() { OverlayLayout { x: 0, y: 96, scale: 1.0 } } else { OverlayLayout::default() }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Riven => "Rivens",
            Self::Relic => "Relic rewards",
            Self::Arbitration => "Arbitration",
            Self::ProfitTaker => "Profit-Taker",
            Self::Eidolon => "Eidolon hunt",
            Self::Notice => "Notices",
        }
    }
}

/// An overlay panel's offset (logical pixels) and scale. For a top-right
/// panel, `x` in from the monitor's right edge and `y` down from its top; for
/// a [bottom-centre](OverlayKind::bottom_centre) one, `x` right of the centre
/// and `y` up from the bottom.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayLayout {
    /// Saved as `right` before panels could be centred.
    #[serde(alias = "right")]
    pub x: i32,
    #[serde(alias = "top")]
    pub y: i32,
    pub scale: f32,
}

impl Default for OverlayLayout {
    fn default() -> Self {
        Self { x: 32, y: 32, scale: 1.0 }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            setup_complete: false,
            inventory_source: InventorySource::None,
            wf_api_server: "127.0.0.1:8742".into(),
            wf_api_log: true,
            helper_poll_minutes: 10,
            ee_log_path: None,
            theme: ThemeChoice::Dark,
            theme_preset: "default".into(),
            corner_style: "soft".into(),
            language: "en".into(),
            inventory_rows: false,
            riven_compact: false,
            riven_hotkey: "Ctrl+Alt+R".into(),
            review_hotkey: "Ctrl+Alt+P".into(),
            overlay_enabled: true,
            overlay_monitor: None,
            overlay_layouts: BTreeMap::new(),
            legacy_overlay_layout: None,
            checklist: Default::default(),
            ui_scale: 1.0,
            landing_view: "inventory".into(),
            hidden_views: Vec::new(),
            keep_in_background: false,
            show_spoilers: false,
            notify_whispers: true,
            notify_trades: true,
            notify_arbitrations: true,
            runs_completed_only: false,
            notify_fissures: false,
            arbi_favorites: Vec::new(),
            cycle_alerts: Vec::new(),
            cycle_alert_minutes: 3,
            fissure_alert_missions: Vec::new(),
            fissure_alert_steel_path: false,
            value_scope: ValueScope::PrimePartsOnly,
            value_min_plat: 0,
            keep_spare_copies: 0,
            wfm_email: None,
            wfm_auto_status: true,
            wfm_orders_follow_trades: false,
            player_name: None,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        let mut s: Self = std::fs::read_to_string(paths::settings_file())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        s.migrate();
        s
    }

    /// Carries the single overlay layout of older versions over to every
    /// top-right kind (a top-right offset means nothing to a centred one), and
    /// the old Cetus cycle alert to Earth, which now names that same cycle.
    fn migrate(&mut self) {
        if let Some(layout) = self.legacy_overlay_layout.take() {
            for kind in OverlayKind::ALL.into_iter().filter(|k| !k.bottom_centre()) {
                self.overlay_layouts.entry(kind).or_insert(layout);
            }
        }
        if let Some(i) = self.cycle_alerts.iter().position(|a| a == "Cetus") {
            self.cycle_alerts.remove(i);
            if !self.cycle_alerts.iter().any(|a| a == "Earth") {
                self.cycle_alerts.push("Earth".into());
            }
        }
    }

    pub fn overlay_layout(&self, kind: OverlayKind) -> OverlayLayout {
        self.overlay_layouts.get(&kind).copied().unwrap_or_else(|| kind.default_layout())
    }

    pub fn save(&self) -> crate::Result<()> {
        let text = serde_json::to_string_pretty(self)?;
        atomic_file::write(&paths::settings_file(), text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cetus_cycle_alert_becomes_earth() {
        let mut s: Settings = serde_json::from_str(r#"{"cycle_alerts": ["Duviri", "Cetus"]}"#).unwrap();
        s.migrate();
        assert_eq!(s.cycle_alerts, ["Duviri", "Earth"]);
        let mut s: Settings = serde_json::from_str(r#"{"cycle_alerts": ["Earth", "Cetus"]}"#).unwrap();
        s.migrate();
        assert_eq!(s.cycle_alerts, ["Earth"]);
    }

    #[test]
    fn the_old_single_overlay_layout_goes_to_every_kind() {
        let mut s: Settings = serde_json::from_str(r#"{"overlay_layout": {"right": 100, "top": 50, "scale": 1.5}}"#).unwrap();
        s.migrate();
        let old = OverlayLayout { x: 100, y: 50, scale: 1.5 };
        assert!(OverlayKind::ALL.iter().filter(|k| !k.bottom_centre()).all(|&k| s.overlay_layout(k) == old));
        // The relic row keeps its bottom-centre place.
        assert_eq!(s.overlay_layout(OverlayKind::Relic), OverlayKind::Relic.default_layout());
        let saved = serde_json::to_value(&s).unwrap();
        assert!(saved.get("overlay_layout").is_none());
        assert_eq!(saved["overlay_layouts"]["profit-taker"]["x"], 100);
        // Layouts saved per kind before they were x/y still read.
        let s: Settings = serde_json::from_str(r#"{"overlay_layouts": {"riven": {"right": 7, "top": 9, "scale": 1.0}}}"#).unwrap();
        assert_eq!((s.overlay_layout(OverlayKind::Riven).x, s.overlay_layout(OverlayKind::Riven).y), (7, 9));
    }
}
