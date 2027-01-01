//! Component kit matching the original's look (original: `ThemedPanel.svelte`,
//! `ThemedButton.svelte`, `SegmentedControl.svelte`, `HeaderTabs.svelte`,
//! `SummaryStrip.svelte`, `src/styles/components.css`).

use egui::{Align, Color32, CornerRadius, FontId, Frame, ImageSource, Layout, Margin, Response, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2};

use crate::assets;
use crate::theme::{self, *};

/// What fills the rest of a view beside a left `egui::Panel`: the panel draws
/// its separator at its edge, so this keeps the same 12 px gap after the line
/// as the panel's frame keeps before it.
pub fn beside_left_panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new().inner_margin(Margin { left: 12, right: 0, top: 0, bottom: 0 }).show(ui, add).inner
}

/// Panel card: surface fill, faint gold border.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(BG_SURFACE())
        .stroke(Stroke::new(1.0, BORDER_STRONG()))
        .corner_radius(RADIUS_LG())
        .inner_margin(Margin::same(14))
        .show(ui, add)
        .inner
}

/// A `card` that works as one big button. The frame's click sense is registered
/// below its contents, so buttons inside still take their own clicks; the border
/// lights up on hover like `grid_card`'s.
pub fn clickable_card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) -> Response {
    ui.scope_builder(egui::UiBuilder::new().sense(Sense::click()), |ui| {
        let border = if ui.response().hovered() { ACCENT_DIM() } else { BORDER_STRONG() };
        Frame::new()
            .fill(BG_SURFACE())
            .stroke(Stroke::new(1.0, border))
            .corner_radius(RADIUS_LG())
            .inner_margin(Margin::same(14))
            .show(ui, add);
    })
    .response
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Inner card on a raised surface.
pub fn raised<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(BG_RAISED())
        .stroke(Stroke::new(1.0, BORDER()))
        .corner_radius(RADIUS_MD())
        .inner_margin(Margin::same(10))
        .show(ui, add)
        .inner
}

/// Large page title, with an optional count in parentheses.
pub fn page_title(ui: &mut Ui, title: &str, count: Option<usize>) {
    let text = match count {
        Some(n) => format!("{title} ({n})"),
        None => title.to_string(),
    };
    ui.label(RichText::new(text).font(FontId::new(32.0, theme::display_bold())).color(TEXT()));
}

pub fn page_subtitle(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(13.0).color(TEXT_SECONDARY()));
}

/// Underline tabs; returns true when the selection changed.
pub fn tabs<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, items: &[(T, String)]) -> bool {
    let mut changed = false;
    let (left, width) = (ui.cursor().left(), ui.available_width());
    // Wraps on narrow windows instead of pushing the page wider.
    let row = ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (value, label) in items {
            let selected = *current == *value;
            let color = if selected { TEXT() } else { TEXT_SECONDARY() };
            let galley = ui.painter().layout_no_wrap(label.clone(), FontId::new(15.0, theme::display_light()), color);
            let size = vec2(galley.size().x + 28.0, 34.0);
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            let color = if resp.hovered() && !selected { TEXT() } else { color };
            ui.painter().galley_with_override_text_color(
                pos2(rect.center().x - galley.size().x / 2.0, rect.center().y - galley.size().y / 2.0 - 2.0),
                galley,
                color,
            );
            if selected {
                let r = egui::Rect::from_min_max(pos2(rect.left(), rect.bottom() - 2.0), rect.right_bottom());
                ui.painter().rect_filled(r, 0.0, TEXT());
            }
            if resp.clicked() && !selected {
                *current = *value;
                changed = true;
            }
        }
    });
    // Measured from the row, not the cursor: inside a horizontal layout (Relics'
    // toolbar) the cursor ends up to the right of the tabs, not below them.
    let y = row.response.rect.bottom();
    ui.painter().hline(left..=left + width, y, Stroke::new(1.0, BORDER_SUBTLE()));
    ui.add_space(8.0);
    changed
}

/// Small uppercase badge.
pub fn pill(ui: &mut Ui, text: &str, color: Color32) -> Response {
    Frame::new()
        .fill(alpha(color, 0.14))
        .stroke(Stroke::new(1.0, alpha(color, 0.45)))
        .corner_radius(RADIUS_SM())
        .inner_margin(Margin::symmetric(6, 1))
        .show(ui, |ui| ui.label(RichText::new(text.to_uppercase()).size(10.5).color(color).family(theme::body_strong())))
        .response
}

/// Copies of a relic family in the inventory as a "×N" pill, gold when any are
/// owned; hover breaks the total down by refinement. `counts` is indexed like
/// [`Refinement::ALL`](fluffyframe_core::services::item_database::Refinement::ALL).
pub fn relic_owned(ui: &mut Ui, counts: [u64; 4]) -> Response {
    use fluffyframe_core::services::item_database::Refinement;
    let total: u64 = counts.iter().sum();
    let color = if total > 0 { ACCENT_BRIGHT() } else { TEXT_MUTED() };
    let resp = pill(ui, &format!("×{total}"), color);
    if total == 0 {
        return resp.on_hover_text(crate::i18n::tr("None in inventory"));
    }
    let breakdown: Vec<String> = Refinement::ALL
        .iter()
        .zip(counts)
        .filter(|(_, n)| *n > 0)
        .map(|(r, n)| format!("{}: {n}", crate::i18n::tr(r.label())))
        .collect();
    resp.on_hover_text(breakdown.join("\n"))
}

/// Void marker: the in-game Void symbol, tinted gold, on a gold badge.
pub fn void_marker(ui: &mut Ui, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().rect(rect, CornerRadius::same((size * 0.3) as u8), alpha(ACCENT(), 0.22), Stroke::new(1.0, alpha(ACCENT(), 0.7)), egui::StrokeKind::Inside);
        egui::Image::new(assets::VOID).tint(ACCENT_BRIGHT()).paint_at(ui, rect.shrink(size * 0.15));
    }
    resp
}

/// Gold-outlined toggle chip (original: `.chip` buttons).
pub fn chip(ui: &mut Ui, selected: bool, text: &str) -> Response {
    icon_chip(ui, selected, None, text)
}

/// [`chip`] with a small icon before the text.
pub fn icon_chip(ui: &mut Ui, selected: bool, icon: Option<ImageSource<'static>>, text: &str) -> Response {
    let (fill, stroke, color) = if selected {
        (alpha(ACCENT(), 0.14), ACCENT(), ACCENT_BRIGHT())
    } else {
        (BG_RAISED(), BORDER_STRONG(), TEXT_SECONDARY())
    };
    let text = RichText::new(text).size(12.5).color(color);
    let btn = match icon {
        Some(icon) => egui::Button::image_and_text(egui::Image::new(icon).fit_to_exact_size(vec2(16.0, 16.0)), text),
        None => egui::Button::new(text),
    };
    let btn = btn
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(RADIUS_SM())
        .min_size(vec2(0.0, 26.0));
    ui.add(btn)
}

/// A muted "?" that explains the control beside it on hover.
pub fn hint(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Label::new(RichText::new("?").strong().color(TEXT_MUTED())).sense(egui::Sense::hover()))
        .on_hover_cursor(egui::CursorIcon::Help)
        .on_hover_text(text)
}

/// Solid gold button.
pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(TEXT_ON_ACCENT()).family(theme::body_strong()))
            .fill(ACCENT())
            .stroke(Stroke::NONE)
            .corner_radius(RADIUS_MD())
            .min_size(vec2(0.0, 34.0)),
    )
}

/// Outlined secondary button.
pub fn ghost_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text).size(12.5).color(TEXT_SECONDARY()))
            .fill(BG_RAISED())
            .stroke(Stroke::new(1.0, BORDER_STRONG()))
            .corner_radius(RADIUS_SM())
            .min_size(vec2(0.0, 28.0)),
    )
}

/// UPPERCASE muted caption.
pub fn caption(ui: &mut Ui, text: &str) -> Response {
    ui.label(RichText::new(text.to_uppercase()).size(11.0).color(TEXT_MUTED()).family(theme::body_strong()))
}

/// Card heading in the display font.
pub fn card_title(ui: &mut Ui, text: &str) -> Response {
    ui.label(RichText::new(text).font(FontId::new(17.0, theme::display_bold())).color(TEXT()))
}

pub fn icon(ui: &mut Ui, src: ImageSource<'static>, size: f32) -> Response {
    ui.add(egui::Image::new(src).fit_to_exact_size(Vec2::splat(size)))
}

/// [`icon`] clipped to a circle (square images: planet cycle art).
pub fn round_icon(ui: &mut Ui, src: ImageSource<'static>, size: f32) -> Response {
    ui.add(egui::Image::new(src).fit_to_exact_size(Vec2::splat(size)).corner_radius(size / 2.0))
}

/// Remote image (item art) with a fixed box.
pub fn remote_image(ui: &mut Ui, url: Option<&str>, size: Vec2) -> Response {
    match url {
        Some(u) => ui.add(web_image(u.to_string()).fit_to_exact_size(size).maintain_aspect_ratio(true)),
        None => ui.allocate_response(size, Sense::hover()),
    }
}

/// A remote image; white symbol art (claws, ability icons) takes the text
/// colour so it stays visible on light themes.
fn web_image<'a>(source: impl Into<egui::ImageSource<'a>>) -> egui::Image<'a> {
    let source = source.into();
    let glyph = matches!(&source, egui::ImageSource::Uri(u) if fluffyframe_core::services::item_database::is_glyph_icon(u));
    let image = egui::Image::new(source);
    if glyph { image.tint(TEXT()) } else { image }
}

/// Paints a remote image centred in `rect`, scaled to fit without stretching
/// (mod cards are portrait, arcane bases landscape).
pub fn paint_image_fit<'a>(ui: &Ui, source: impl Into<egui::ImageSource<'a>>, rect: egui::Rect) {
    let image = web_image(source).fit_to_exact_size(rect.size()).maintain_aspect_ratio(true);
    let size = image.load_and_calc_size(ui, rect.size()).unwrap_or(rect.size());
    image.paint_at(ui, egui::Rect::from_center_size(rect.center(), size));
}

/// Platinum icon + value ("—" when unknown).
pub fn plat(ui: &mut Ui, value: Option<f64>, size: f32) {
    ui.spacing_mut().item_spacing.x = 3.0;
    icon(ui, assets::PLATINUM, size);
    let text = match value {
        Some(v) if v.fract() == 0.0 || v >= 10.0 => format!("{v:.0}"),
        Some(v) => format!("{v:.1}"),
        None => "-".into(),
    };
    ui.label(RichText::new(text).family(theme::body_strong()).color(if value.is_some() { TEXT() } else { TEXT_MUTED() }));
}

pub fn ducats(ui: &mut Ui, value: Option<u32>, size: f32) {
    ui.spacing_mut().item_spacing.x = 3.0;
    icon(ui, assets::DUCATS_SMALL, size);
    let text = value.map(|v| v.to_string()).unwrap_or_else(|| "-".into());
    ui.label(RichText::new(text).family(theme::body_strong()).color(if value.is_some() { ACCENT() } else { TEXT_MUTED() }));
}

/// Round "done" tick (the checklist's circle): an outline ring, filled with a
/// check mark when `done`. Clicking it is the caller's business.
pub fn tick(ui: &mut Ui, done: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let c = rect.center();
    if done {
        p.circle_filled(c, 9.5, POSITIVE());
        let stroke = Stroke::new(2.0, BG_SURFACE());
        p.line_segment([c + vec2(-4.5, 0.2), c + vec2(-1.2, 3.5)], stroke);
        p.line_segment([c + vec2(-1.2, 3.5), c + vec2(4.8, -3.2)], stroke);
    } else {
        let color = if resp.hovered() { TEXT_SECONDARY() } else { TEXT_MUTED() };
        p.circle_stroke(c, 9.0, Stroke::new(1.5, color));
    }
    resp
}

/// Clock glyph + time left, as a muted inline timer.
pub fn timer(ui: &mut Ui, text: &str) {
    ui.spacing_mut().item_spacing.x = 3.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
    let p = ui.painter();
    let stroke = Stroke::new(1.2, TEXT_MUTED());
    p.circle_stroke(rect.center(), 5.0, stroke);
    p.line_segment([rect.center(), rect.center() + vec2(0.0, -3.2)], stroke);
    p.line_segment([rect.center(), rect.center() + vec2(2.4, 0.0)], stroke);
    ui.label(RichText::new(text).size(12.0).color(TEXT_MUTED()));
}

/// Space kept between a [`popup`] and the app window's edges.
const POPUP_PAD: f32 = 32.0;

/// The most a modal's contents may take, inside `margin` on each side, so the
/// modal stays within the app window (less [`POPUP_PAD`]) however small it is.
pub fn modal_max_size(ctx: &egui::Context, margin: f32) -> Vec2 {
    (ctx.content_rect().shrink(POPUP_PAD).size() - Vec2::splat(2.0 * margin)).max(Vec2::splat(120.0))
}

/// A modal panel filling the app window (less [`POPUP_PAD`]) over a dimmed
/// background, with `title` and a close button on top. Its size follows the
/// window each frame, so resizing the app resizes it. Escape or a click on the
/// background closes it too. Returns false once it should close.
pub fn popup(ctx: &egui::Context, id: &str, title: &str, add: impl FnOnce(&mut Ui)) -> bool {
    const MARGIN: i8 = 18;
    let inner = modal_max_size(ctx, MARGIN as f32);
    let frame = Frame::new()
        .fill(BG_POPUP())
        .stroke(Stroke::new(1.0, BORDER_STRONG()))
        .corner_radius(RADIUS_LG())
        .inner_margin(Margin::same(MARGIN));
    let mut close = false;
    let resp = egui::Modal::new(egui::Id::unique(id)).frame(frame).show(ctx, |ui| {
        ui.set_min_size(inner);
        ui.set_max_size(inner);
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).font(FontId::new(22.0, theme::display_bold())).color(TEXT()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = ui.button("✕").clicked();
            });
        });
        ui.separator();
        add(ui);
    });
    !(close || resp.should_close())
}

/// Below this width a [`report_columns`] body stacks.
const REPORT_TWO_COLUMNS: f32 = 980.0;

/// Two top-aligned columns on a detail page (an arbitration's report, a
/// syndicate's overview), the left one taking `left_share` of the width (at
/// least 380 px), stacked when the window is too narrow for both. Kept in one
/// place so those pages read alike.
pub fn report_columns(ui: &mut Ui, left_share: f32, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    let width = ui.available_width();
    if width < REPORT_TWO_COLUMNS {
        left(ui);
        right(ui);
        return;
    }
    let left_width = (width * left_share).max(380.0);
    let gap = 12.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.allocate_ui_with_layout(vec2(left_width, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(left_width);
            left(ui);
        });
        ui.allocate_ui_with_layout(vec2(width - left_width - gap, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(width - left_width - gap);
            right(ui);
        });
    });
}

/// Thin progress bar.
pub fn progress(ui: &mut Ui, frac: f32, color: Color32, height: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let r = CornerRadius::same((height / 2.0) as u8);
    ui.painter().rect_filled(rect, r, BG_HOVER());
    let mut fill = rect;
    fill.set_width(rect.width() * frac.clamp(0.0, 1.0));
    if fill.width() > 0.5 {
        ui.painter().rect_filled(fill, r, color);
    }
    resp
}

/// Lays out `n` fixed-size cards in a virtualized responsive grid.
pub fn card_grid(ui: &mut Ui, min_width: f32, height: f32, n: usize, add: impl FnMut(&mut Ui, usize)) {
    grid_sections(ui, vec![GridSection::new(min_width, height, n, add)]);
}

type CellFn<'a> = Box<dyn FnMut(&mut Ui, usize) + 'a>;
type HeightFn<'a> = Box<dyn Fn(usize) -> f32 + 'a>;

/// One block of cells inside [`grid_sections`].
pub struct GridSection<'a> {
    title: Option<String>,
    min_width: f32,
    height: f32,
    /// Per-cell height; each row is as tall as its tallest cell, like a CSS grid.
    height_of: Option<HeightFn<'a>>,
    /// Height as `min(width, max_width) × ratio` (fixed-shape cards).
    aspect: Option<(f32, f32)>,
    gap: f32,
    n: usize,
    add: CellFn<'a>,
    /// Cell to keep in view when the grid reflows (see [`GridSection::reveal`]).
    reveal: Option<usize>,
}

impl<'a> GridSection<'a> {
    pub fn new(min_width: f32, height: f32, n: usize, add: impl FnMut(&mut Ui, usize) + 'a) -> Self {
        Self { title: None, min_width, height, height_of: None, aspect: None, gap: 12.0, n, add: Box::new(add), reveal: None }
    }

    /// Cells keep a shape: height = `min(cell width, max_width) × ratio`.
    pub fn aspect(mut self, ratio: f32, max_width: f32) -> Self {
        self.aspect = Some((ratio, max_width));
        self
    }

    /// Cells sized by content (rows take their tallest cell); `height` becomes unused.
    pub fn heights(mut self, height_of: impl Fn(usize) -> f32 + 'a) -> Self {
        self.height_of = Some(Box::new(height_of));
        self
    }

    /// Caption shown above the section (only when it has cells).
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    /// Keep cell `i` in view when the grid's width changes (a side panel opens
    /// or closes, the window resizes): its cards reflow, and the grid scrolls
    /// just enough to bring the cell to the nearer edge.
    pub fn reveal(mut self, i: Option<usize>) -> Self {
        self.reveal = i.filter(|i| *i < self.n);
        self
    }
}

/// Grids stacked in one scroll area; only visible cells are built.
pub fn grid_sections(ui: &mut Ui, mut sections: Vec<GridSection<'_>>) {
    const TITLE_H: f32 = 34.0;
    let avail = ui.available_width() - 14.0;
    // Width last frame: a change means the cells reflowed (see `reveal`).
    // Keyed on the container, not an auto id: a panel opening adds widgets
    // before the grid and would shift that.
    let width_id = ui.scope_id().with("grid-width");
    let last_width: Option<f32> = ui.data(|d| d.get_temp(width_id));
    ui.data_mut(|d| d.insert_temp(width_id, avail));
    let reflowed = last_width.is_some_and(|w| (w - avail).abs() > 0.5);
    egui::ScrollArea::vertical().auto_shrink(false).show_viewport(ui, |ui, viewport| {
        let origin = ui.max_rect().min;
        let mut y = 0.0;
        for (si, s) in sections.iter_mut().enumerate().filter(|(_, s)| s.n > 0) {
            if let Some(title) = &s.title {
                if y > 0.0 {
                    y += 12.0;
                }
                let rect = egui::Rect::from_min_size(origin + vec2(0.0, y), vec2(avail, TITLE_H));
                if ui.is_rect_visible(rect) {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)), |ui| {
                        ui.label(RichText::new(title.to_uppercase()).font(FontId::new(14.0, theme::display())).color(TEXT_MUTED()));
                    });
                }
                y += TITLE_H;
            }
            let cols = (((avail + s.gap) / (s.min_width + s.gap)).floor() as usize).max(1);
            let width = (avail - s.gap * (cols - 1) as f32) / cols as f32;
            let rows = s.n.div_ceil(cols);
            // Row tops relative to the section start; tops[rows] is its height.
            let mut tops = Vec::with_capacity(rows + 1);
            let mut top = 0.0;
            for row in 0..rows {
                tops.push(top);
                let h = match (&s.height_of, s.aspect) {
                    (Some(f), _) => (row * cols..((row + 1) * cols).min(s.n)).map(f).fold(0.0, f32::max),
                    (None, Some((ratio, max_w))) => width.min(max_w) * ratio,
                    (None, None) => s.height,
                };
                top += h + s.gap;
            }
            tops.push(top);
            if reflowed && let Some(i) = s.reveal {
                let (row, col) = (i / cols, i % cols);
                let min = origin + vec2(col as f32 * (width + s.gap), y + tops[row]);
                let rect = egui::Rect::from_min_size(min, vec2(width, tops[row + 1] - tops[row] - s.gap));
                // No alignment: the least scroll that shows it (top or bottom edge).
                ui.scroll_to_rect(rect, None);
            }
            let first = tops.partition_point(|t| y + t <= viewport.min.y).saturating_sub(1);
            let last = tops.partition_point(|t| y + t < viewport.max.y).min(rows);
            for row in first..last {
                let height = tops[row + 1] - tops[row] - s.gap;
                for c in 0..cols {
                    let i = row * cols + c;
                    if i >= s.n {
                        break;
                    }
                    let min = origin + vec2(c as f32 * (width + s.gap), y + tops[row]);
                    let rect = egui::Rect::from_min_size(min, vec2(width, height));
                    ui.scope_builder(egui::UiBuilder::new().id_salt((si, i)).max_rect(rect).layout(Layout::top_down(Align::Min)), |ui| {
                        ui.set_width(width);
                        ui.set_height(height);
                        (s.add)(ui, i);
                    });
                }
            }
            y += top;
        }
        // Content size from the top: `set_min_size` would measure from the cursor,
        // which sits below the drawn rows, and inflate the scroll range.
        ui.expand_to_include_rect(egui::Rect::from_min_size(origin, vec2(avail, y)));
    });
}

/// Clickable card frame of a fixed size; returns the click response.
pub fn grid_card(ui: &mut Ui, highlight: Option<Color32>, add: impl FnOnce(&mut Ui)) -> Response {
    let rect = ui.max_rect();
    let resp = ui.interact(rect, ui.next_auto_id(), Sense::click());
    let stroke = match highlight {
        Some(c) => Stroke::new(1.0, c),
        None if resp.hovered() => Stroke::new(1.0, ACCENT_DIM()),
        None => Stroke::new(1.0, BORDER_STRONG()),
    };
    ui.painter().rect(rect, RADIUS_LG(), BG_SURFACE(), stroke, egui::StrokeKind::Inside);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(1.0)).layout(Layout::top_down(Align::Min)));
    add(&mut child);
    resp
}

/// Big number + label, as in Mastery's summary strip.
pub fn big_stat(ui: &mut Ui, value: &str, label: &str, color: Color32) {
    keep_together(ui, |ui| {
        ui.label(RichText::new(value).font(FontId::new(40.0, theme::display_bold())).color(color));
        ui.label(RichText::new(label).font(FontId::new(22.0, theme::display())).color(TEXT_SECONDARY()));
    });
}

/// Circular progress ring with a centred percentage.
pub fn ring(ui: &mut Ui, frac: f32, size: f32, color: Color32, caption_text: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let c = rect.center();
    let r = size / 2.0 - 6.0;
    let painter = ui.painter();
    painter.circle_stroke(c, r, Stroke::new(6.0, BG_HOVER()));
    let steps = 64;
    let end = std::f32::consts::TAU * frac.clamp(0.0, 1.0);
    let pts: Vec<_> = (0..=steps)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + end * i as f32 / steps as f32;
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    painter.add(egui::Shape::line(pts, Stroke::new(6.0, color)));
    painter.text(c - vec2(0.0, 6.0), egui::Align2::CENTER_CENTER, format!("{:.1}%", frac * 100.0), FontId::new(22.0, theme::display_bold()), TEXT());
    painter.text(c + vec2(0.0, 14.0), egui::Align2::CENTER_CENTER, caption_text.to_uppercase(), FontId::new(10.0, theme::body_strong()), TEXT_MUTED());
}

/// "have/need ✓" / "✗".
pub fn have_need(ui: &mut Ui, have: u64, need: u64) {
    let ok = have >= need;
    ui.label(RichText::new(format!("{}/{}", compact_num(have), compact_num(need))).color(TEXT()));
    ui.label(RichText::new(if ok { "✔" } else { "✖" }).color(if ok { POSITIVE() } else { NEGATIVE() }).size(12.0));
}

/// 1_500_000 → "1.5M", 916 → "916".
pub fn compact_num(n: u64) -> String {
    match n {
        0..=9_999 => n.to_string(),
        // 999,950+ would print "1000.0K".
        10_000..=999_949 => trim_zero(format!("{:.1}K", n as f64 / 1e3)),
        _ => trim_zero(format!("{:.1}M", n as f64 / 1e6)),
    }
}

fn trim_zero(s: String) -> String {
    s.replace(".0K", "K").replace(".0M", "M")
}

/// Search input with a magnifier hint.
pub fn search(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    ui.add(
        egui::TextEdit::singleline(text)
            .hint_text(format!("🔍  {hint}"))
            .desired_width(width)
            .margin(Margin::symmetric(10, 6)),
    )
}

/// Empty-state box with a dashed feel.
pub fn empty(ui: &mut Ui, title: &str, body: &str) {
    ui.add_space(20.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(title).color(TEXT()).family(theme::body_strong()));
        ui.label(RichText::new(body).size(12.5).color(TEXT_MUTED()));
    });
    ui.add_space(20.0);
}

/// A labelled select-like ComboBox in the filter bar.
/// `add` as one unit in a wrapping row. egui wraps a row only before a plain
/// widget, whose size it knows; a group (label + combo, number + caption) is
/// placed first and overflows. This remembers the group's width from the last
/// frame and starts a new line when it won't fit.
pub fn keep_together<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let id = ui.next_auto_id().with("keep-together");
    let width: Option<f32> = ui.data(|d| d.get_temp(id));
    let mid_row = ui.cursor().left() > ui.max_rect().left() + 0.5;
    if ui.layout().main_wrap && mid_row && width.is_some_and(|w| w > ui.available_size_before_wrap().x) {
        ui.end_row();
    }
    let r = ui.horizontal(add);
    ui.data_mut(|d| d.insert_temp(id, r.response.rect.width()));
    r.inner
}

/// `n` side-by-side columns when each can be at least `min_width` wide, else
/// stacked; `add(ui, column)` fills column `column` either way.
pub fn responsive_columns(ui: &mut Ui, min_width: f32, n: usize, mut add: impl FnMut(&mut Ui, usize)) {
    let gap = ui.spacing().item_spacing.x;
    if ui.available_width() + gap >= n as f32 * (min_width + gap) {
        ui.columns(n, |cols| {
            for (i, col) in cols.iter_mut().enumerate() {
                add(col, i);
            }
        });
    } else {
        for i in 0..n {
            add(ui, i);
        }
    }
}

/// How many `min_width` cells fit in a row (at least 1, at most `max`).
pub fn fit_columns(ui: &Ui, min_width: f32, max: usize) -> usize {
    let gap = ui.spacing().item_spacing.x;
    (((ui.available_width() + gap) / (min_width + gap)) as usize).clamp(1, max)
}

/// Per-row count for `n` items when at most `fit` fit in a row, spread evenly
/// over the rows needed (7 with room for 6 → 4 + 3, not 6 + 1).
pub fn balanced(fit: usize, n: usize) -> usize {
    let rows = n.div_ceil(fit.max(1)).max(1);
    n.div_ceil(rows).max(1)
}

/// A row with `right` (a timer, a value) right-aligned and `left` in the space
/// that remains, truncated instead of running underneath `right` on narrow windows.
pub fn split_row(ui: &mut Ui, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            right(ui);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                left(ui);
            });
        });
    });
}

pub fn labelled<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    keep_together(ui, |ui| {
        ui.label(RichText::new(label).size(11.5).color(TEXT_MUTED()));
        add(ui)
    })
}


/// Segmented control (original: `SegmentedControl.svelte`); returns true on change.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    keep_together(ui, |ui| Frame::new()
        .fill(BG_RAISED())
        .stroke(Stroke::new(1.0, BORDER()))
        .corner_radius(RADIUS_SM())
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (v, label) in options {
                    let selected = *value == *v;
                    let btn = egui::Button::new(RichText::new(*label).size(12.5).color(if selected { TEXT_ON_ACCENT() } else { TEXT_SECONDARY() }))
                        .fill(if selected { ACCENT() } else { egui::Color32::TRANSPARENT })
                        .stroke(Stroke::NONE)
                        .corner_radius(RADIUS_SM())
                        .min_size(vec2(0.0, 24.0));
                    if ui.add(btn).clicked() && !selected {
                        *value = *v;
                        changed = true;
                    }
                }
            });
        }));
    changed
}

/// Theme gallery: one swatch card per original preset; returns the picked id.
pub fn theme_picker(ui: &mut Ui, current: &str) -> Option<String> {
    let mut picked = None;
    let presets = theme::preset_list();
    let w = 172.0;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for (id, label, p) in presets {
            let selected = id == current;
            let (rect, resp) = ui.allocate_exact_size(vec2(w, 64.0), Sense::click());
            let stroke = if selected {
                Stroke::new(2.0, ACCENT())
            } else if resp.hovered() {
                Stroke::new(1.0, ACCENT_DIM())
            } else {
                Stroke::new(1.0, BORDER_STRONG())
            };
            let painter = ui.painter();
            painter.rect(rect, RADIUS_MD(), p.bg_base, stroke, egui::StrokeKind::Inside);
            let inner = rect.shrink(8.0);
            painter.rect_filled(egui::Rect::from_min_size(inner.min, vec2(inner.width(), 22.0)), RADIUS_SM(), p.bg_surface);
            painter.text(inner.min + vec2(6.0, 11.0), egui::Align2::LEFT_CENTER, label, FontId::new(13.0, theme::body_strong()), p.text_primary);
            for (i, c) in [p.accent, p.accent_bright, p.info, p.success, p.danger].iter().enumerate() {
                painter.circle_filled(pos2(inner.left() + 8.0 + i as f32 * 16.0, inner.bottom() - 8.0), 6.0, *c);
            }
            if resp.on_hover_text(label).clicked() {
                picked = Some(id.to_string());
            }
        }
    });
    picked
}

#[cfg(test)]
mod tests {
    #[test]
    fn compact() {
        assert_eq!(super::compact_num(916), "916");
        assert_eq!(super::compact_num(65_000), "65K");
        assert_eq!(super::compact_num(1_500_000), "1.5M");
    }
}
