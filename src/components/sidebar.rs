//! Navigation sidebar (original: `Sidebar.svelte`, `src/lib/viewRegistry.ts`).

use egui::{FontId, RichText, Sense, Stroke, Ui, pos2, vec2};

use crate::assets;
use crate::components::ui;
use crate::theme::{self, *};
use crate::views::ViewName;
use crate::i18n::tr;

pub const WIDTH: f32 = 250.0;
pub const COLLAPSED_WIDTH: f32 = 64.0;

fn nav_item(ui: &mut Ui, selected: bool, collapsed: bool, icon: egui::ImageSource<'static>, label: &str) -> egui::Response {
    let height = 40.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, RADIUS_MD(), alpha(ACCENT(), 0.13));
        painter.rect_filled(egui::Rect::from_min_size(rect.min, vec2(3.0, height)), 1.0, ACCENT());
    } else if resp.hovered() {
        painter.rect_filled(rect, RADIUS_MD(), theme::alpha(TEXT(), 0.05));
    }
    let icon_rect = egui::Rect::from_center_size(pos2(rect.left() + 26.0, rect.center().y), vec2(24.0, 24.0));
    let hovered = resp.hovered();
    let tint = if selected { ACCENT_BRIGHT() } else { TEXT() };
    egui::Image::new(icon).tint(tint).paint_at(ui, icon_rect);
    if !collapsed {
        // Original `.nav-btn`: Rajdhani 500, secondary text until hovered.
        let color = if selected { ACCENT() } else if hovered { TEXT() } else { TEXT_SECONDARY() };
        ui.painter().text(
            pos2(rect.left() + 48.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            FontId::new(15.0, theme::display()),
            color,
        );
    }
    if collapsed { resp.on_hover_text(label) } else { resp }
}

/// How the sidebar is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Kept open beside the page.
    Pinned,
    /// Icons only.
    Collapsed,
    /// Opened over the page while hovered.
    Peek,
}

/// Draws the sidebar; true when its pin button was clicked.
pub fn show(ui: &mut Ui, current: &mut ViewName, hidden: &[String], mode: Mode) -> bool {
    let collapsed = mode == Mode::Collapsed;
    ui.add_space(14.0);
    let label = match mode {
        Mode::Pinned => format!("‹   {}", tr("Collapse")),
        Mode::Collapsed => "›".to_string(),
        Mode::Peek => format!("›   {}", tr("Keep open")),
    };
    let resp = ui.add(egui::Label::new(RichText::new(label).font(FontId::new(15.0, theme::display())).color(TEXT_SECONDARY())).sense(Sense::click()));
    let toggled = resp.clicked();
    ui.add_space(10.0);
    // The views scroll above the pinned Feedback item: all of them need ~600 px,
    // more than the minimum window leaves.
    let footer = 40.0 + 12.0 + ui.spacing().item_spacing.y;
    egui::ScrollArea::vertical()
        .id_salt("sidebar-views")
        .max_height((ui.available_height() - footer).max(0.0))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for view in ViewName::SIDEBAR {
                if view.hideable() && hidden.iter().any(|h| h == view.id()) {
                    continue;
                }
                if nav_item(ui, *current == view, collapsed, assets::view_icon(view), view.label()).clicked() {
                    *current = view;
                }
                ui.add_space(3.0);
            }
        });
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
        ui.add_space(12.0);
        let feedback = nav_item(ui, false, collapsed, assets::TRADE, tr("Feedback"));
        if feedback.clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(format!("{}/issues", fluffyframe_core::config::app_meta::REPO_URL)));
        }
    });
    let r = ui.max_rect();
    ui.painter().vline(r.right() + 7.0, r.y_range(), Stroke::new(1.0, BORDER()));
    let _ = ui::caption;
    toggled
}
