//! Settings (original: `src/views/SettingsView.svelte`, `src/components/settings/*`).
//! Overlay and OCR settings are gone along with those features.

use egui::{Align, FontId, Layout, RichText, Ui};
use fluffyframe_core::config::{app_meta, constants, paths};
use fluffyframe_core::services::riven_good_rolls;
use fluffyframe_core::config::settings::{InventorySource, OverlayKind, Settings, ValueScope};

use super::ViewName;
use crate::components::ui as kit;
use crate::components::wf_api_server::{self, ServerField};
use crate::ipc::{Backend, DataCmd, InventoryCmd, LogCmd, PriceCmd};
use crate::stores::{self, AppState};
use crate::theme::{self, *};
use crate::i18n::{tr, trf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    General,
    Notifications,
    Inventory,
    Appearance,
    About,
}

#[derive(Default)]
pub struct SettingsView {
    tab: Tab,
    ee_log_edit: Option<String>,
    server_field: ServerField,
    fissure_mission: String,
    /// The hotkey whose button waits for the new key.
    recording_hotkey: Option<crate::hotkey::Action>,
    /// Monitors for the overlay picker, listed when the panel is first shown.
    monitors: Option<Vec<fluffyframe_overlay::Monitor>>,
    /// The overlay panel whose layout the edit, reset and test buttons act on.
    overlay_kind: OverlayKind,
}

/// `kind`'s panel filled with made-up data that looks like the real thing,
/// built by the same code: for placing it (edit mode) and previewing it.
fn overlay_sample(kind: OverlayKind) -> fluffyframe_overlay::overlay::Panel {
    match kind {
        OverlayKind::Riven => crate::riven_overlay::sample(),
        OverlayKind::Relic => crate::relic_overlay::sample(),
        OverlayKind::Arbitration => crate::arbi_overlay::sample(),
        OverlayKind::ProfitTaker => crate::pt_overlay::sample(),
        OverlayKind::Eidolon => crate::eidolon_overlay::sample(),
        // The trade-review hotkey's notice (market worker).
        OverlayKind::Notice => fluffyframe_overlay::overlay::Panel {
            title: tr("warframe.market review").into(),
            lines: vec![trf("Positive review sent to {}.", &[&"Tenno-Trader"]).into()],
        },
    }
}

/// Page width cap (original: `max-w-[1320px]`, centered).
const MAX_WIDTH: f32 = 1320.0;
/// Panel layout (original `.settings-masonry`: `columns: 3 320px; column-gap: .85rem`).
const MAX_COLUMNS: usize = 3;
const MIN_COLUMN_WIDTH: f32 = 320.0;
const GAP: f32 = 13.0;

/// `add` in a column at most [`MAX_WIDTH`] wide, centered in the available width.
fn centered<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let avail = ui.available_rect_before_wrap();
    let w = avail.width().min(MAX_WIDTH);
    let rect = egui::Rect::from_min_size(egui::pos2(avail.center().x - w / 2.0, avail.top()), egui::vec2(w, avail.height()));
    let inner = ui.scope_builder(egui::UiBuilder::new().max_rect(rect), add);
    // Claim the full width so a surrounding scroll area keeps its scrollbar at
    // the window edge.
    ui.expand_to_include_rect(egui::Rect::from_min_max(avail.left_top(), egui::pos2(avail.right(), inner.response.rect.bottom())));
    inner.inner
}

/// As many columns as fit at [`MIN_COLUMN_WIDTH`] (1 to [`MAX_COLUMNS`]); each
/// panel goes into the currently shortest column, so the columns stay balanced.
struct Masonry<'a> {
    cols: &'a mut [Ui],
}

impl Masonry<'_> {
    fn count(width: f32) -> usize {
        (((width + GAP) / (MIN_COLUMN_WIDTH + GAP)).floor() as usize).clamp(1, MAX_COLUMNS)
    }

    fn panel(&mut self, title: &str, add: impl FnOnce(&mut Ui)) {
        let ui = self.cols.iter_mut().min_by(|a, b| a.cursor().top().total_cmp(&b.cursor().top())).expect("at least one column");
        kit::card(ui, |ui| {
            ui.set_width(ui.available_width());
            // Columns are justified; panel contents are not (wrapped labels
            // would be stretched to the full width, buttons too).
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.label(RichText::new(title).font(FontId::new(17.0, theme::display_bold())));
                ui.add_space(6.0);
                add(ui);
            });
        });
        ui.add_space(GAP);
    }
}

/// Label on the left, control on the right.
fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(Layout::right_to_left(Align::Center), add);
    });
    ui.add_space(2.0);
}

/// A "?" that explains its row on hover.
fn hint(ui: &mut Ui, text: &str) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
    let color = if resp.hovered() { ACCENT() } else { TEXT_MUTED() };
    ui.painter().circle_stroke(rect.center(), 6.5, egui::Stroke::new(1.0, color));
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional(10.0), color);
    resp.on_hover_text(text);
}

fn toggle(ui: &mut Ui, label: &str, value: &mut bool) {
    row(ui, label, |ui| {
        ui.checkbox(value, "");
    });
}

/// Corners and inventory layout: the Style panel's rows the setup wizard also shows.
pub(super) fn style_rows(ui: &mut Ui, s: &mut Settings) {
    row(ui, tr("Corners"), |ui| {
        let opts: [(&str, &str); 3] = [("sharp", tr("Sharp")), ("soft", tr("Soft")), ("round", tr("Round"))];
        let mut idx = opts.iter().position(|(k, _)| *k == s.corner_style).unwrap_or(1);
        // right-to-left layout: show the control as one widget
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let options: Vec<(usize, &str)> = opts.iter().enumerate().map(|(i, (_, l))| (i, *l)).collect();
            if kit::segmented(ui, &mut idx, &options) {
                s.corner_style = opts[idx].0.to_string();
            }
        });
    });
    row(ui, tr("Inventory layout"), |ui| {
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            kit::segmented(ui, &mut s.inventory_rows, &[(false, tr(tr("Cards"))), (true, tr(tr("Rows")))]);
        });
    });
    ui.label(RichText::new(tr("How the inventory grid shows items.")).size(11.5).color(TEXT_MUTED()));
}

/// The spoiler covers' toggle and what it does, in Settings and the setup wizard.
pub(super) fn spoilers_toggle(ui: &mut Ui, s: &mut Settings) {
    toggle(ui, tr("Show features not unlocked yet"), &mut s.show_spoilers);
    ui.label(
        RichText::new(tr("Off: what your inventory shows as locked (Steel Path, rivens, Archon Hunts, open worlds…) is covered, with what it takes to unlock it."))
            .size(11.5)
            .color(TEXT_MUTED()),
    );
}

impl SettingsView {
    pub fn ui(&mut self, ui: &mut Ui, state: &mut AppState, backend: &Backend) {
        let mut s = stores::settings(backend);
        let before = s.clone();

        centered(ui, |ui| {
            ui.horizontal(|ui| {
                kit::page_title(ui, tr("Settings"), None);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(tr("Changes apply automatically.")).size(12.0).color(TEXT_MUTED()));
                });
            });
            kit::tabs(
                ui,
                &mut self.tab,
                &[
                    (Tab::General, tr(tr("General")).into()),
                    (Tab::Notifications, tr(tr("Notifications")).into()),
                    (Tab::Inventory, tr(tr("Inventory & Mastery")).into()),
                    (Tab::Appearance, tr(tr("Appearance")).into()),
                    (Tab::About, tr(tr("About")).into()),
                ],
            );
        });

        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            centered(ui, |ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                ui.columns(Masonry::count(ui.available_width()), |cols| {
                    let m = &mut Masonry { cols };
                    match self.tab {
                        Tab::General => self.general(m, state, backend, &mut s),
                        Tab::Notifications => self.notifications(m, &mut s),
                        Tab::Inventory => self.inventory(m, state, backend, &mut s),
                        Tab::Appearance => self.appearance(m, &mut s),
                        Tab::About => self.about(m),
                    }
                });
            });
        });

        if s.language != before.language {
            crate::theme::apply_language(ui.ctx(), &s.language);
        }
        if s.theme_preset != before.theme_preset || s.corner_style != before.corner_style {
            stores::apply_theme(ui.ctx(), &s);
        }
        let language_changed = s.language != before.language;
        let source_changed = s.inventory_source != before.inventory_source;
        let log_changed = s.ee_log_path != before.ee_log_path;
        if !s.overlay_enabled && before.overlay_enabled {
            backend.overlay.hide();
        }
        for action in crate::hotkey::Action::ALL {
            let combo = crate::hotkey::combo(&s, action);
            if combo != crate::hotkey::combo(&before, action) {
                backend.hotkeys.set(action, combo);
            }
        }
        if serde_json::to_string(&s).ok() != serde_json::to_string(&before).ok() {
            stores::update_settings(backend, |cur| *cur = s);
        }
        if language_changed {
            backend.data(DataCmd::LoadGameText);
        }
        if source_changed {
            backend.inventory(InventoryCmd::SourceChanged);
        }
        if log_changed {
            backend.log(LogCmd::PathChanged);
        }
    }

    fn general(&mut self, m: &mut Masonry, state: &AppState, backend: &Backend, s: &mut Settings) {
        m.panel(tr("Game log"), |ui| {
            match &state.ee_log {
                Some(p) => {
                    kit::caption(ui, tr("Following"));
                    ui.add(egui::Label::new(RichText::new(p.display().to_string()).size(12.0).color(TEXT_SECONDARY())).wrap_mode(egui::TextWrapMode::Truncate))
                        .on_hover_text(p.display().to_string());
                }
                None => {
                    ui.label(RichText::new(tr("EE.log not found.")).size(12.0).color(WARNING()));
                }
            }
            ui.add_space(4.0);
            let edit = self.ee_log_edit.get_or_insert_with(|| s.ee_log_path.clone().unwrap_or_default());
            ui.add(egui::TextEdit::singleline(edit).hint_text(tr("Auto-detect")).desired_width(f32::INFINITY));
            ui.horizontal_wrapped(|ui| {
                if kit::ghost_button(ui, tr("Browse…")).clicked()
                    && let Some(p) = rfd::FileDialog::new().add_filter("EE.log", &["log"]).pick_file()
                {
                    *edit = p.display().to_string();
                }
                if kit::ghost_button(ui, tr("Apply")).clicked() {
                    s.ee_log_path = Some(edit.trim().to_string()).filter(|p| !p.is_empty());
                }
            });
            #[cfg(target_os = "linux")]
            ui.label(RichText::new(tr("On Steam, `PROTON_LOG=1 %command%` in Warframe's launch options makes events arrive sooner.")).size(11.5).color(TEXT_MUTED()));
        });
        m.panel(tr("Data"), |ui| {
            ui.label(RichText::new(paths::data_dir().display().to_string()).size(12.0).color(TEXT_SECONDARY()));
            ui.horizontal_wrapped(|ui| {
                if kit::ghost_button(ui, tr("Open data folder")).clicked() {
                    fluffyframe_core::services::open_path::open(paths::data_dir());
                }
                if kit::ghost_button(ui, tr("Reload game data")).clicked() {
                    backend.data(DataCmd::ReloadGameData);
                }
                if kit::ghost_button(ui, tr("Refresh all prices")).clicked() {
                    backend.prices(PriceCmd::RefreshAll);
                }
                kit::hint(ui, tr("Clears the price cache and fetches every price again from warframe.market. It allows about 3 requests per second, so a large inventory takes several minutes; prices stay blank until they arrive."));
            });
            ui.add_space(4.0);
            if kit::ghost_button(ui, tr("Run setup again")).clicked() {
                s.setup_complete = false;
            }
        });
        self.hotkeys(m, backend, s);
        self.overlay(m, backend, s);
        m.panel(tr("Startup"), |ui| {
            row(ui, tr("Open on"), |ui| {
                egui::ComboBox::from_id_salt("landing")
                    .width(140.0)
                    .selected_text(ViewName::from_id(&s.landing_view).unwrap_or(ViewName::Inventory).label())
                    .show_ui(ui, |ui| {
                        for v in ViewName::SIDEBAR {
                            ui.selectable_value(&mut s.landing_view, v.id().to_string(), v.label());
                        }
                    });
            });
            ui.add_space(4.0);
            crate::tray::setting_ui(ui, &mut s.keep_in_background);
        });
    }

    /// Every hotkey in one box: a row each, what it does in a hint tooltip.
    fn hotkeys(&mut self, m: &mut Masonry, backend: &Backend, s: &mut Settings) {
        use crate::hotkey::{self, Action, Status};
        m.panel(tr("Hotkeys"), |ui| {
            let note = |ui: &mut Ui, text: &str| {
                ui.label(RichText::new(text).size(11.5).color(TEXT_MUTED()));
            };
            // Desktop-owned keys (Linux), and those not bound yet.
            let mut owned: Vec<Action> = Vec::new();
            let mut unbound: Vec<Action> = Vec::new();
            for action in Action::ALL {
                let (name, about) = match action {
                    Action::CheckRiven => (
                        tr("Check riven"),
                        tr("Press it on the riven cycle screen to read the new roll at once, instead of waiting ~10 s for the game log."),
                    ),
                    Action::ReviewTrade => (
                        tr("Review trade"),
                        tr("Press it after a trade to leave its partner a positive warframe.market review. Partners you already reviewed are skipped."),
                    ),
                };
                let status = backend.hotkeys.status(action);
                let desktop = backend.hotkeys.desktop_owned(action);
                let recording = self.recording_hotkey == Some(action);
                ui.horizontal(|ui| {
                    ui.label(name).on_hover_text(about);
                    hint(ui, about);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if desktop {
                            owned.push(action);
                            let key = match &status {
                                Status::Portal(key) if !key.is_empty() => Some(key.clone()),
                                Status::Starting => {
                                    ui.spinner();
                                    return;
                                }
                                // Hyprland doesn't tell the portal: look in its binds.
                                _ => backend.hotkeys.desktop_key(action),
                            };
                            match key {
                                Some(key) => {
                                    ui.label(RichText::new(key).strong()).on_hover_text(tr("Your desktop owns this key: change it in its keyboard shortcut settings."));
                                }
                                None => {
                                    ui.label(RichText::new(tr("Not bound")).color(WARNING()));
                                    unbound.push(action);
                                }
                            }
                            return;
                        }
                        if kit::ghost_button(ui, tr("Reset")).clicked() {
                            *hotkey::combo_mut(s, action) = hotkey::combo(&Settings::default(), action).to_string();
                            self.recording_hotkey = None;
                        }
                        let label = if recording { tr("Press a key…") } else { hotkey::combo(s, action) };
                        if kit::ghost_button(ui, label).clicked() {
                            self.recording_hotkey = if recording { None } else { Some(action) };
                        }
                    });
                });
                #[cfg(target_os = "linux")]
                if unbound.contains(&action) {
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        ui.add(egui::Label::new(RichText::new(hotkey::portal_shortcut(action)).monospace().size(11.5)).selectable(true))
                            .on_hover_text(tr("The shortcut to bind: select it to copy."));
                    });
                }
                if recording {
                    let pressed = ui.input(|i| {
                        i.events.iter().find_map(|e| match e {
                            egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                            _ => None,
                        })
                    });
                    match pressed {
                        Some((egui::Key::Escape, _)) => self.recording_hotkey = None,
                        Some((key, modifiers)) => match hotkey::combo_of(modifiers, key) {
                            Some(combo) => {
                                *hotkey::combo_mut(s, action) = combo;
                                self.recording_hotkey = None;
                            }
                            None => note(ui, tr("That key can't be a global hotkey.")),
                        },
                        None => note(ui, tr("Hold the modifiers and press the key; Esc cancels.")),
                    }
                }
                if let Status::Failed(e) = &status {
                    ui.label(RichText::new(trf(tr("Couldn't register this key: {}"), &[e])).size(12.0).color(WARNING()));
                }
                ui.add_space(4.0);
            }
            // How desktop-owned keys are bound or changed, whether or not they are yet.
            #[cfg(target_os = "linux")]
            if let Some(&first) = unbound.first().or(owned.first()) {
                ui.separator();
                if unbound.is_empty() {
                    note(ui, tr("Your desktop owns these keys: change them in its keyboard shortcut settings (KDE, GNOME)."));
                } else {
                    note(ui, tr("Your desktop owns these keys: bind each shortcut shown above to a key in its keyboard shortcut settings (KDE, GNOME)."));
                }
                let bind = hyprland_bind(hotkey::combo(s, first), first);
                note(ui, &trf(tr("On Hyprland, add a bind for each to its config, e.g. `{}`"), &[&bind]));
            }
            #[cfg(not(target_os = "linux"))]
            let _ = (&owned, &unbound);
        });
    }

    fn overlay(&mut self, m: &mut Masonry, backend: &Backend, s: &mut Settings) {
        m.panel(tr("In-game overlay"), |ui| {
            toggle(ui, tr("Show riven cycles over the game"), &mut s.overlay_enabled);
            let monitors = self.monitors.get_or_insert_with(|| {
                fluffyframe_overlay::monitors::monitors().unwrap_or_else(|e| {
                    log::warn!("listing monitors: {e:#}");
                    Vec::new()
                })
            });
            row(ui, tr("Monitor"), |ui| {
                let auto = tr("Automatic");
                let label = |m: &fluffyframe_overlay::Monitor| format!("{} ({}×{})", m.name, m.width, m.height);
                let selected = s.overlay_monitor.as_deref().map_or(auto.to_string(), |n| {
                    monitors.iter().find(|m| m.name == n).map_or(n.to_string(), label)
                });
                egui::ComboBox::from_id_salt("overlay-monitor").width(180.0).selected_text(selected).show_ui(ui, |ui| {
                    ui.selectable_value(&mut s.overlay_monitor, None, auto);
                    for m in monitors.iter() {
                        ui.selectable_value(&mut s.overlay_monitor, Some(m.name.clone()), label(m));
                    }
                });
            });
            ui.label(RichText::new(tr("Automatic: the focused monitor on Wayland, the first one elsewhere.")).size(11.5).color(TEXT_MUTED()));
            ui.add_space(4.0);
            // The panel placed in edit mode when none of its kind is up.
            // Edit mode places the panel with made-up data: as big as it really gets.
            let sample = |kind: OverlayKind| (kind.id(), overlay_sample(kind));
            let mut kind = self.overlay_kind;
            row(ui, tr("Panel"), |ui| {
                egui::ComboBox::from_id_salt("overlay-kind").width(180.0).selected_text(tr(kind.label())).show_ui(ui, |ui| {
                    for k in OverlayKind::ALL {
                        ui.selectable_value(&mut kind, k, tr(k.label()));
                    }
                });
            });
            if kind != self.overlay_kind {
                self.overlay_kind = kind;
                if backend.overlay.editing() {
                    backend.overlay.set_editing(Some(sample(kind)));
                }
            }
            ui.label(RichText::new(tr("Each panel has its own place and size.")).size(11.5).color(TEXT_MUTED()));
            ui.horizontal_wrapped(|ui| {
                let editing = backend.overlay.editing();
                let label = if editing { tr("Lock layout") } else { tr("Edit layout") };
                if kit::ghost_button(ui, label).clicked() {
                    backend.overlay.set_editing((!editing).then(|| sample(kind)));
                }
                if kit::ghost_button(ui, tr("Reset layout")).clicked() {
                    s.overlay_layouts.remove(&kind);
                    backend.overlay.set_layout(kind.id(), crate::ipc::overlay_layout(kind, s.overlay_layout(kind)));
                }
            });
            if backend.overlay.editing() {
                ui.label(RichText::new(tr("The overlay is unlocked: drag it, or its corner to resize. Its position and size are saved when locked.")).size(11.5).color(WARNING()));
            }
            if kit::ghost_button(ui, tr("Show test panel")).clicked() {
                backend.overlay.show_for(kind.id(), s.overlay_monitor.as_deref(), overlay_sample(kind), std::time::Duration::from_secs(5));
            }
        });
    }

    fn notifications(&mut self, m: &mut Masonry, s: &mut Settings) {
        m.panel(tr("Desktop notifications"), |ui| {
            toggle(ui, tr("In-game whispers"), &mut s.notify_whispers);
            toggle(ui, tr("Completed trades"), &mut s.notify_trades);
            toggle(ui, tr("Favorite arbitrations"), &mut s.notify_arbitrations);
            ui.label(RichText::new(tr("Pick favorite nodes in World › Arbitrations.")).size(11.5).color(TEXT_MUTED()));
        });
        m.panel(tr("Void fissure alerts"), |ui| {
            toggle(ui, tr("Notify for matching fissures"), &mut s.notify_fissures);
            toggle(ui, tr("Steel Path only"), &mut s.fissure_alert_steel_path);
            ui.horizontal_wrapped(|ui| {
                let mut remove = None;
                for (i, m) in s.fissure_alert_missions.iter().enumerate() {
                    if kit::chip(ui, true, &format!("{m}  ✕")).clicked() {
                        remove = Some(i);
                    }
                }
                if let Some(i) = remove {
                    s.fissure_alert_missions.remove(i);
                }
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.fissure_mission).hint_text(tr("Mission type, e.g. Survival")).desired_width(180.0));
                if kit::ghost_button(ui, tr("Add")).clicked() && !self.fissure_mission.trim().is_empty() {
                    s.fissure_alert_missions.push(self.fissure_mission.trim().to_string());
                    self.fissure_mission.clear();
                }
            });
        });
    }

    fn inventory(&mut self, m: &mut Masonry, state: &AppState, backend: &Backend, s: &mut Settings) {
        m.panel(tr("Inventory source"), |ui| {
            for source in [InventorySource::Game, InventorySource::Server, InventorySource::ImportedJson, InventorySource::AlecaFrame, InventorySource::None] {
                if source == InventorySource::Game {
                    wf_api_server::game_source(ui, &mut s.inventory_source);
                } else {
                    ui.radio_value(&mut s.inventory_source, source, tr(source.label()));
                }
                if source == InventorySource::Server {
                    self.server_field.ui(ui, backend, s);
                }
            }
            if matches!(s.inventory_source, InventorySource::Game | InventorySource::Server) {
                ui.add_space(4.0);
                row(ui, tr("Minutes between reads"), |ui| {
                    ui.add(egui::DragValue::new(&mut s.helper_poll_minutes).range(2..=120));
                });
                if kit::ghost_button(ui, tr("Read now")).clicked() {
                    backend.inventory(InventoryCmd::RefreshNow);
                }
                if let Some(f) = state.helper.last_failure {
                    ui.label(RichText::new(f.hint()).size(12.0).color(WARNING()));
                }
                #[cfg(target_os = "linux")]
                if s.inventory_source == InventorySource::Game {
                    ui.label(RichText::new(tr("Reading game memory needs ptrace access: `sudo setcap cap_sys_ptrace+ep <path to fluffyframe>`.")).size(11.5).color(TEXT_MUTED()));
                }
            }
        });
        m.panel(tr("Import & export"), |ui| {
            if kit::ghost_button(ui, tr("Import inventory JSON / AlecaFrame cache…")).clicked()
                && let Some(path) = rfd::FileDialog::new().add_filter("Inventory", &["json", "dat", "txt"]).pick_file()
            {
                backend.import_inventory(path);
            }
            ui.add_space(4.0);
            if state.inventory.is_some()
                && kit::ghost_button(ui, tr("Export inventory…")).clicked()
                && let Some(path) = rfd::FileDialog::new().set_file_name("inventory.json").save_file()
            {
                backend.inventory(InventoryCmd::Export(path));
            }
            ui.label(RichText::new(tr("Export writes indented JSON instead of the single long line DE sends.")).size(11.5).color(TEXT_MUTED()));
        });
        m.panel(tr("Value estimate"), |ui| {
            ui.radio_value(&mut s.value_scope, ValueScope::PrimePartsOnly, tr("Prime parts only"));
            ui.radio_value(&mut s.value_scope, ValueScope::AllTradables, tr("All tradables"));
            row(ui, tr("Ignore items below"), |ui| {
                ui.add(egui::DragValue::new(&mut s.value_min_plat).range(0..=1000).suffix(" p"));
            });
            row(ui, tr("Spare copies kept"), |ui| {
                ui.add(egui::DragValue::new(&mut s.keep_spare_copies).range(0..=20));
            });
        });
    }

    fn appearance(&mut self, m: &mut Masonry, s: &mut Settings) {
        m.panel(tr("Language"), |ui| {
            let current = crate::i18n::LOCALES.iter().find(|l| l.code == s.language).map_or("English", |l| l.name);
            egui::ComboBox::from_id_salt("language").width(180.0).selected_text(current).show_ui(ui, |ui| {
                for l in crate::i18n::LOCALES {
                    ui.selectable_value(&mut s.language, l.code.to_string(), l.name);
                }
            });
            ui.label(RichText::new(tr("Game data (item and stat names) stays in English.")).size(11.5).color(TEXT_MUTED()));
        });
        m.panel(tr("Presets"), |ui| {
            let label = theme::preset_list().into_iter().find(|(id, ..)| *id == s.theme_preset).map(|(_, l, _)| l).unwrap_or("Orokin Gold");
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Theme")).color(TEXT_MUTED()));
                ui.label(RichText::new(label).family(theme::body_strong()));
            });
            ui.add_space(6.0);
            if let Some(id) = kit::theme_picker(ui, &s.theme_preset) {
                s.theme_preset = id;
            }
            ui.add_space(6.0);
            if ui.add(egui::Button::new(RichText::new(tr("Restore All Defaults")).color(NEGATIVE())).stroke(egui::Stroke::new(1.0, NEGATIVE()))).clicked() {
                s.theme_preset = "default".into();
                s.corner_style = "soft".into();
                s.ui_scale = 1.0;
                s.inventory_rows = false;
            }
        });
        m.panel(tr("Style"), |ui| {
            style_rows(ui, s);
            row(ui, tr("Riven cards"), |ui| {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    kit::segmented(ui, &mut s.riven_compact, &[(false, tr(tr("Full"))), (true, tr(tr("Compact")))]);
                });
            });
        });
        m.panel(tr("App size"), |ui| {
            ui.label(tr("Interface scale"));
            ui.label(RichText::new(tr("Zooms the whole app.")).size(11.5).color(TEXT_MUTED()));
            // Rescaling mid-drag moves the slider under the cursor: apply on
            // release, or right away for typed values and arrow keys.
            let resp = ui.add(egui::Slider::new(&mut s.ui_scale, 0.75..=1.75).step_by(0.05).show_value(true));
            if resp.drag_stopped() || (resp.changed() && !resp.dragged()) {
                stores::apply_theme(ui.ctx(), s);
            }
        });
        m.panel(tr("Sidebar views"), |ui| {
            for v in ViewName::SIDEBAR.into_iter().filter(|v| v.hideable()) {
                let mut shown = !s.hidden_views.iter().any(|h| h == v.id());
                row(ui, v.label(), |ui| {
                    if ui.checkbox(&mut shown, "").changed() {
                        s.hidden_views.retain(|h| h != v.id());
                        if !shown {
                            s.hidden_views.push(v.id().to_string());
                        }
                    }
                });
            }
        });
        m.panel(tr("Spoilers"), |ui| spoilers_toggle(ui, s));
    }

    fn about(&mut self, m: &mut Masonry) {
        m.panel(app_meta::APP_NAME, |ui| {
            ui.label(trf("Version {}", &[&app_meta::APP_VERSION]));
            ui.label(RichText::new(tr("Unofficial Warframe companion. A Rust port of WFHelper; inventory reading by wf-api-rust.")).color(TEXT_SECONDARY()));
            ui.add_space(4.0);
            ui.hyperlink_to(tr("Source code"), app_meta::REPO_URL);
            ui.hyperlink_to(tr("WFHelper (original project)"), app_meta::ORIGINAL_REPO_URL);
            ui.hyperlink_to("wf-api-rust", "https://github.com/FluffyPunk/wf-api-rust");
        });
        m.panel(tr("Data sources"), |ui| {
            let sheet = riven_good_rolls::sheet_url();
            let export = constants::PUBLIC_EXPORT_INDEX_URL.replace("{lang}", "en");
            let sources: [(&str, &str, &str); 8] = [
                ("DE Public Export", &export, tr("Items, recipes, relics, riven stats")),
                ("DE world state", constants::WORLD_STATE_URL, tr("Fissures, events, Baro")),
                ("warframe.market", constants::WFM_SITE, tr("Prices, orders, riven auctions")),
                ("browse.wf", constants::ARBITRATION_SCHEDULE_URL, tr("Arbitration schedule")),
                ("drops.warframestat.us", constants::DROPS_URL, tr("Drop tables")),
                ("Warframe Wiki", constants::WIKI_BASE, tr("Item pages")),
                ("WFHelper assets", constants::ICON_MIRROR_BASE, tr("Mod and arcane card art")),
                ("Riven good rolls", &sheet, tr("Community stat recommendations")),
            ];
            for (name, url, what) in sources {
                ui.horizontal(|ui| {
                    ui.hyperlink_to(name, url).on_hover_text(url);
                    ui.label(RichText::new(what).size(12.0).color(TEXT_MUTED()));
                });
            }
            ui.add_space(4.0);
            ui.label(RichText::new(tr("Not affiliated with Digital Extremes.")).size(11.5).color(TEXT_MUTED()));
        });
    }
}

/// A `hyprland.conf` line binding `action`'s portal shortcut to
/// `combo` ("Ctrl+Alt+R" →
/// "bind = CTRL ALT, R, global, fyi.fluffypunk.fluffyframe:check-riven").
#[cfg(target_os = "linux")]
fn hyprland_bind(combo: &str, action: crate::hotkey::Action) -> String {
    let mut parts: Vec<String> = combo.split('+').map(|p| p.trim().to_uppercase()).collect();
    let key = parts.pop().unwrap_or_default();
    let mods: Vec<&str> = parts.iter().map(|m| if m == "CTRL" || m == "CONTROL" { "CTRL" } else { m.as_str() }).collect();
    format!("bind = {}, {key}, global, {}", mods.join(" "), crate::hotkey::portal_shortcut(action))
}
