//! The wf-api server address field, shared by Setup and Settings.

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
        }
    }
}
