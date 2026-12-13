//! The game-reading inventory sources' controls, shared by Setup and Settings:
//! the running game's choice and the wf-api server address field.

use egui::{RichText, Ui};
use fluffyframe_core::config::settings::{InventorySource, Settings};
use fluffyframe_core::services::api_helper_runner;

use crate::i18n::tr;
use crate::ipc::{Backend, InventoryCmd};
use crate::theme::*;

/// The wf-api server's `<host>:<port>`, editable only with that source chosen.
#[derive(Default)]
pub struct ServerField {
    /// The address when the field gained focus, to tell an edit apart.
    before_edit: String,
}

impl ServerField {
    /// A changed address is read from once editing ends, not on every keystroke.
    pub fn ui(&mut self, ui: &mut Ui, backend: &Backend, s: &mut Settings) {
        let selected = s.inventory_source == InventorySource::Server;
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            let edit = egui::TextEdit::singleline(&mut s.wf_api_server).hint_text("127.0.0.1:8742").desired_width(180.0);
            let response = ui.add_enabled(selected, edit);
            let valid = api_helper_runner::server_addr_valid(&s.wf_api_server);
            if selected && !valid {
                ui.label(RichText::new(tr("Enter <ip>:<port>")).size(11.5).color(WARNING()));
            }
            if response.gained_focus() {
                self.before_edit = s.wf_api_server.clone();
            }
            if selected && valid && response.lost_focus() && s.wf_api_server != self.before_edit {
                backend.inventory(InventoryCmd::SourceChanged);
            }
        });
        if selected {
            ui.label(RichText::new(tr("Run `wf-api-rust serve [ADDR]` where the game runs; its /inventory and /health are read from here.")).size(11.5).color(TEXT_MUTED()));
            // The log monitor asks for this every ~10 s: no restart needed.
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                ui.checkbox(&mut s.wf_api_log, tr("Follow the game's live log from it"))
                    .on_hover_text(tr("Game events arrive at once through the server's /log instead of with EE.log, ~10 s late. Needs a Windows build of the server, run in the game's prefix."));
            });
        }
    }
}

/// The "read from the running game" choice. On macOS the game runs in Wine
/// (CrossOver, Whisky), whose memory can't be read from outside its bottle, so
/// the choice is shown disabled, and its tooltip points at the wf-api server.
pub fn game_source(ui: &mut Ui, source: &mut InventorySource) {
    let game = InventorySource::Game;
    let radio = egui::RadioButton::new(*source == game, tr(game.label()));
    let response = ui.add_enabled(!cfg!(target_os = "macos"), radio).on_disabled_hover_text(tr(
        "On macOS the game runs in Wine, whose memory can't be read from outside its bottle: run a wf-api server in the game's bottle and read from it instead.",
    ));
    if response.clicked() {
        *source = game;
    }
}
