//! Draws a [`Panel`] into a premultiplied RGBA pixmap: every platform shows
//! the same pixels.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

use super::Panel;

const PAD: f32 = 14.0;
const TITLE_PX: f32 = 20.0;
const LINE_PX: f32 = 16.0;
const GAP: f32 = 4.0;
/// The panel's width (times its scale), the same whatever it shows: text
/// wraps and chips flow onto more rows, so it never grows across the game.
/// A panel of cards is as wide as its cards instead ([`panel_width`]).
const WIDTH: f32 = 420.0;
const RADIUS: f32 = 8.0;
const GRIP: f32 = 18.0;

const BACKGROUND: [u8; 4] = [12, 14, 20, 222];
const BORDER: [u8; 4] = [212, 175, 106, 160];
const EDIT_BORDER: [u8; 4] = [255, 214, 140, 255];
const TITLE: [u8; 4] = [232, 196, 124, 255];
const TEXT: [u8; 4] = [226, 230, 238, 255];

/// Fonts tried in order for each character (e.g. Latin, then Cyrillic).
pub struct Fonts(Vec<FontRef<'static>>);

impl Fonts {
    pub fn new(data: &[&'static [u8]]) -> Self {
        Self(data.iter().filter_map(|d| FontRef::try_from_slice(d).ok()).collect())
    }

    fn for_char(&self, c: char) -> Option<&FontRef<'static>> {
        self.0.iter().find(|f| f.glyph_id(c).0 != 0).or(self.0.first())
    }

    fn width(&self, text: &str, px: f32) -> f32 {
        text.chars().filter_map(|c| self.for_char(c).map(|f| f.as_scaled(PxScale::from(px)).h_advance(f.glyph_id(c)))).sum()
    }

    /// Draws `text` from `x` with its baseline at `y`, clipped at `max_x`.
    fn draw(&self, pixmap: &mut Pixmap, text: &str, (x, y): (f32, f32), px: f32, max_x: f32, color: [u8; 4]) {
        let mut pen = x;
        for c in text.chars() {
            let Some(font) = self.for_char(c) else { continue };
            let scaled = font.as_scaled(PxScale::from(px));
            let id = font.glyph_id(c);
            let advance = scaled.h_advance(id);
            if pen + advance > max_x {
                break;
            }
            if let Some(outline) = font.outline_glyph(id.with_scale_and_position(px, ab_glyph::point(pen, y))) {
                let bounds = outline.px_bounds();
                outline.draw(|gx, gy, coverage| {
                    blend(pixmap, bounds.min.x as i32 + gx as i32, bounds.min.y as i32 + gy as i32, color, coverage);
                });
            }
            pen += advance;
        }
    }
}

/// Source-over of a straight-alpha colour at `coverage` onto premultiplied pixels.
fn blend(pixmap: &mut Pixmap, x: i32, y: i32, color: [u8; 4], coverage: f32) {
    let (w, h) = (pixmap.width() as i32, pixmap.height() as i32);
    if x < 0 || y < 0 || x >= w || y >= h {
        return;
    }
    let a = f32::from(color[3]) / 255.0 * coverage.clamp(0.0, 1.0);
    let i = ((y * w + x) * 4) as usize;
    let px = &mut pixmap.data_mut()[i..i + 4];
    for c in 0..3 {
        px[c] = (f32::from(color[c]) * a + f32::from(px[c]) * (1.0 - a)).round() as u8;
    }
    px[3] = (a * 255.0 + f32::from(px[3]) * (1.0 - a)).round() as u8;
}

fn rgba(c: [u8; 4]) -> Color {
    Color::from_rgba8(c[0], c[1], c[2], c[3])
}

fn rounded_rect(w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(r, 0.0);
    pb.line_to(w - r, 0.0);
    pb.quad_to(w, 0.0, w, r);
    pb.line_to(w, h - r);
    pb.quad_to(w, h, w - r, h);
    pb.line_to(r, h);
    pb.quad_to(0.0, h, 0.0, h - r);
    pb.line_to(0.0, r);
    pb.quad_to(0.0, 0.0, r, 0.0);
    pb.close();
    pb.finish()
}

/// The resize grip's size at `scale`: the bottom-right square that resizes
/// the panel in edit mode.
pub fn grip(scale: f32) -> f32 {
    (GRIP * scale).max(12.0)
}

/// Rich-line metrics and colours (WFHelper's riven overlay: green buff and red
/// curse rows, coloured grade badges, chips).
const HEADING_PX: f32 = 11.5;
const HEADING_H: f32 = 22.0;
const STAT_H: f32 = 28.0;
const STAT_VALUE_PX: f32 = 16.0;
const STAT_NAME_PX: f32 = 13.5;
const VALUE_COL: f32 = 70.0;
const BADGE_PX: f32 = 12.0;
const QUALITY_PX: f32 = 13.0;
const QUALITY_COL: f32 = 44.0;
const CHIP_PX: f32 = 12.0;
const CHIP_H: f32 = 22.0;
const SPACER: f32 = 8.0;

/// Card metrics (WFHelper's reward overlay: a row of slot cards).
const CARD_W: f32 = 210.0;
const CARD_GAP: f32 = 8.0;
const CARD_PAD: f32 = 8.0;
const CARD_LABEL_PX: f32 = 10.5;
const CARD_LABEL_H: f32 = 15.0;
const CARD_NAME_PX: f32 = 14.0;
const CARD_NAME_H: f32 = 17.0;
const CARD_VALUE_PX: f32 = 14.0;
const CARD_VALUE_H: f32 = 20.0;
const CARD_H: f32 = CARD_PAD * 2.0 + CARD_LABEL_H + CARD_NAME_H * 2.0 + CARD_VALUE_H;

const DIM: [u8; 4] = [140, 152, 172, 255];
const OK: [u8; 4] = [72, 199, 116, 255];
const BAD: [u8; 4] = [255, 90, 90, 255];
const BUFF_ROW: [u8; 4] = [39, 174, 96, 90];
const CURSE_ROW: [u8; 4] = [231, 76, 60, 90];
const BADGE_TEXT: [u8; 4] = [12, 20, 14, 255];
const QUALITY: [u8; 4] = [200, 208, 222, 255];
const CHIP_BG: [u8; 4] = [30, 36, 50, 235];
const CHIP_BORDER: [u8; 4] = [72, 84, 108, 255];
const CHIP_TEXT: [u8; 4] = [170, 182, 200, 255];
const CHIP_MATCH_BG: [u8; 4] = [39, 174, 96, 40];
const CARD_BG: [u8; 4] = [255, 255, 255, 10];
const CARD_BORDER: [u8; 4] = [255, 255, 255, 24];
const CARD_BEST_BG: [u8; 4] = [212, 168, 67, 30];
const CARD_BEST_BORDER: [u8; 4] = [228, 190, 100, 255];

fn fill_rect(pixmap: &mut Pixmap, (x, y, w, h): (f32, f32, f32, f32), r: f32, color: [u8; 4]) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let Some(path) = rounded_rect(w, h, r.min(w / 2.0).min(h / 2.0)) else { return };
    let mut paint = Paint { anti_alias: true, ..Default::default() };
    paint.set_color(rgba(color));
    pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::from_translate(x, y), None);
}

fn stroke_rect(pixmap: &mut Pixmap, (x, y, w, h): (f32, f32, f32, f32), r: f32, color: [u8; 4]) {
    let Some(path) = rounded_rect(w, h, r.min(w / 2.0).min(h / 2.0)) else { return };
    let mut paint = Paint { anti_alias: true, ..Default::default() };
    paint.set_color(rgba(color));
    pixmap.stroke_path(&path, &paint, &Stroke { width: 1.0, ..Default::default() }, Transform::from_translate(x + 0.5, y + 0.5), None);
}

fn fill_circle(pixmap: &mut Pixmap, (cx, cy): (f32, f32), r: f32, color: [u8; 4]) {
    let Some(path) = PathBuilder::from_circle(cx, cy, r) else { return };
    let mut paint = Paint { anti_alias: true, ..Default::default() };
    paint.set_color(rgba(color));
    pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

/// Width of a badge holding `text`.
fn badge_width(fonts: &Fonts, text: &str, k: f32) -> f32 {
    (fonts.width(text, BADGE_PX * k) + 10.0 * k).max(28.0 * k)
}

/// Draws a badge with its left edge at `x`, centred on `cy`; returns its width.
fn draw_badge(pixmap: &mut Pixmap, fonts: &Fonts, badge: &super::Badge, (x, cy): (f32, f32), k: f32) -> f32 {
    let w = badge_width(fonts, &badge.text, k);
    let h = 19.0 * k;
    fill_rect(pixmap, (x, cy - h / 2.0, w, h), 4.0 * k, badge.color);
    let tw = fonts.width(&badge.text, BADGE_PX * k);
    // Centred text ends right at its box: clip a pixel past it.
    fonts.draw(pixmap, &badge.text, (x + (w - tw) / 2.0, cy + BADGE_PX * k * 0.36), BADGE_PX * k, x + w + k, BADGE_TEXT);
    w
}

/// `text` broken at spaces into lines no wider than `width` (a word wider
/// than that gets a line of its own and is clipped).
fn wrap_text(fonts: &Fonts, text: &str, px: f32, width: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match lines.last_mut() {
            Some(line) if fonts.width(&format!("{line} {word}"), px) <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

/// A chip line's chips laid out in rows within `width` (the first row after
/// the label): each chip's (row, x offset, width).
fn chip_rows(fonts: &Fonts, label_w: f32, chips: &[(String, bool)], width: f32, k: f32) -> Vec<(usize, f32, f32)> {
    let gap = 6.0 * k;
    let (mut row, mut x) = (0, label_w + gap);
    chips
        .iter()
        .map(|(text, _)| {
            let w = fonts.width(text, CHIP_PX * k) + 16.0 * k;
            if x + w > width && x > label_w + gap {
                row += 1;
                x = 0.0;
            }
            let at = (row, x, w);
            x += w + gap;
            at
        })
        .collect()
}

/// A line's height laid out `width` wide.
fn line_height(line: &super::Line, fonts: &Fonts, k: f32, line_px: f32, gap: f32, width: f32) -> f32 {
    use super::Line;
    match line {
        Line::Text(t) => wrap_text(fonts, t, line_px, width).len() as f32 * (line_px + gap),
        Line::Heading { .. } => HEADING_H * k,
        Line::Stat(_) => STAT_H * k,
        Line::Chips { label, chips, .. } => {
            let label_w = fonts.width(&label.to_uppercase(), CHIP_PX * k);
            let rows = chip_rows(fonts, label_w, chips, width, k).last().map_or(0, |c| c.0) + 1;
            rows as f32 * (CHIP_H + 5.0) * k + 2.0 * k
        }
        Line::Cards(_) => CARD_H * k,
        Line::Gap => SPACER * k,
    }
}

/// The panel's width at scale `k`: [`WIDTH`], or as wide as its widest row
/// of cards (one card's width when the row is empty).
fn panel_width(panel: &Panel, k: f32) -> f32 {
    let cards = panel.lines.iter().filter_map(|l| if let super::Line::Cards(c) = l { Some(c.len().max(1)) } else { None }).max();
    let width = cards.map_or(WIDTH, |n| PAD * 2.0 + n as f32 * CARD_W + (n - 1) as f32 * CARD_GAP);
    (width * k).ceil()
}

/// Draws a card in `rect`: its label, its name on up to two lines, its values.
fn draw_card(pixmap: &mut Pixmap, fonts: &Fonts, card: &super::Card, (x, y, w, h): (f32, f32, f32, f32), k: f32) {
    let rect = (x, y, w, h);
    fill_rect(pixmap, rect, 6.0 * k, if card.best { CARD_BEST_BG } else { CARD_BG });
    stroke_rect(pixmap, rect, 6.0 * k, if card.best { CARD_BEST_BORDER } else { CARD_BORDER });
    let (left, right) = (x + CARD_PAD * k, x + w - CARD_PAD * k);
    let mut top = y + CARD_PAD * k;
    let label_px = CARD_LABEL_PX * k;
    let cy = top + CARD_LABEL_H * k / 2.0;
    fonts.draw(pixmap, &card.label.to_uppercase(), (left, cy + label_px * 0.36), label_px, right, if card.best { TITLE } else { DIM });
    top += CARD_LABEL_H * k;
    // Two lines, like the game's own cards; the rest is clipped.
    let name_px = CARD_NAME_PX * k;
    let mut lines = wrap_text(fonts, &card.name, name_px, right - left);
    if lines.len() > 2 {
        let rest = lines.split_off(1).join(" ");
        lines.push(rest);
    }
    for (i, line) in lines.iter().enumerate() {
        let cy = top + (i as f32 + 0.5) * CARD_NAME_H * k;
        fonts.draw(pixmap, line, (left, cy + name_px * 0.36), name_px, right, TEXT);
    }
    top += CARD_NAME_H * 2.0 * k;
    let value_px = CARD_VALUE_PX * k;
    let cy = top + CARD_VALUE_H * k / 2.0;
    // Badges right-aligned on the values' row; the values stop short of them.
    let gap = 4.0 * k;
    let badges_w: f32 = card.markers.iter().map(|b| badge_width(fonts, &b.text, k) + gap).sum();
    let mut bx = right - badges_w + gap;
    for badge in &card.markers {
        bx += draw_badge(pixmap, fonts, badge, (bx, cy), k) + gap;
    }
    let values_right = if card.markers.is_empty() { right } else { right - badges_w };
    let mut vx = left;
    for (text, color) in &card.values {
        fonts.draw(pixmap, text, (vx, cy + value_px * 0.36), value_px, values_right, *color);
        vx += fonts.width(text, value_px) + 10.0 * k;
    }
}

/// The panel's pixels (premultiplied RGBA, row-major, no padding), every size
/// times `scale`. In edit mode it has a bright border and a resize grip.
pub fn render(panel: &Panel, fonts: &Fonts, scale: f32, editing: bool) -> Option<Pixmap> {
    use super::Line;
    let k = scale.clamp(super::MIN_SCALE, super::MAX_SCALE);
    let (pad, title_px, line_px, gap) = (PAD * k, TITLE_PX * k, LINE_PX * k, GAP * k);
    let width = panel_width(panel, k);
    let inner = width - pad * 2.0;
    let lines: f32 = panel.lines.iter().map(|l| line_height(l, fonts, k, line_px, gap, inner)).sum::<f32>()
        + if panel.lines.is_empty() { 0.0 } else { gap * 2.0 };
    let height = (pad * 2.0 + title_px + lines).ceil();
    let mut pixmap = Pixmap::new(width as u32, height as u32)?;

    let shape = rounded_rect(width - 1.0, height - 1.0, RADIUS * k)?;
    let mut paint = Paint { anti_alias: true, ..Default::default() };
    let at = Transform::from_translate(0.5, 0.5);
    paint.set_color(rgba(BACKGROUND));
    pixmap.fill_path(&shape, &paint, FillRule::Winding, at, None);
    let (border, border_w) = if editing { (EDIT_BORDER, 2.0) } else { (BORDER, 1.0) };
    paint.set_color(rgba(border));
    pixmap.stroke_path(&shape, &paint, &Stroke { width: border_w, ..Default::default() }, at, None);
    if editing {
        // Three diagonal ridges in the corner: drag here to resize.
        let g = grip(k);
        let mut pb = PathBuilder::new();
        for i in 1..=3 {
            let d = g * i as f32 / 3.5;
            pb.move_to(width - 4.0 - d, height - 4.0);
            pb.line_to(width - 4.0, height - 4.0 - d);
        }
        if let Some(ridges) = pb.finish() {
            pixmap.stroke_path(&ridges, &paint, &Stroke { width: 1.5, ..Default::default() }, Transform::identity(), None);
        }
    }

    let max_x = width - pad;
    let mut y = pad + title_px * 0.8;
    fonts.draw(&mut pixmap, &panel.title, (pad, y), title_px, max_x, TITLE);
    y += title_px * 0.2 + gap * 2.0;
    for line in &panel.lines {
        let h = line_height(line, fonts, k, line_px, gap, inner);
        match line {
            Line::Text(text) => {
                for (i, part) in wrap_text(fonts, text, line_px, inner).iter().enumerate() {
                    fonts.draw(&mut pixmap, part, (pad, y + line_px + i as f32 * (line_px + gap)), line_px, max_x, TEXT);
                }
            }
            Line::Heading { text, accent, badges } => {
                let cy = y + h / 2.0;
                let text = text.to_uppercase();
                fonts.draw(&mut pixmap, &text, (pad, cy + HEADING_PX * k * 0.36), HEADING_PX * k, max_x, if *accent { TITLE } else { DIM });
                let mut x = pad + fonts.width(&text, HEADING_PX * k) + 8.0 * k;
                for badge in badges {
                    x += draw_badge(&mut pixmap, fonts, badge, (x, cy), k) + 6.0 * k;
                }
            }
            Line::Stat(s) => {
                let row = (pad - 6.0 * k, y + 1.0 * k, inner + 12.0 * k, h - 2.0 * k);
                fill_rect(&mut pixmap, row, 4.0 * k, if s.curse { CURSE_ROW } else { BUFF_ROW });
                let cy = y + h / 2.0;
                fill_circle(&mut pixmap, (pad + 4.0 * k, cy), 4.0 * k, s.dot);
                let value_px = STAT_VALUE_PX * k;
                let value_right = pad + (12.0 + VALUE_COL) * k;
                let vw = fonts.width(&s.value, value_px);
                // Right-aligned: it ends exactly at the edge, so clip a pixel past it.
                fonts.draw(&mut pixmap, &s.value, (value_right - vw, cy + value_px * 0.36), value_px, value_right + k, TEXT);
                // Right side: the quality number at the edge, the grade badge before it.
                let mut right = max_x;
                if let Some(quality) = &s.quality {
                    let qpx = QUALITY_PX * k;
                    let qw = fonts.width(quality, qpx);
                    fonts.draw(&mut pixmap, quality, (right - qw, cy + qpx * 0.36), qpx, right + k, QUALITY);
                    right -= QUALITY_COL * k + 6.0 * k;
                }
                if let Some(badge) = &s.grade {
                    let bw = badge_width(fonts, &badge.text, k);
                    draw_badge(&mut pixmap, fonts, badge, (right - bw, cy), k);
                    right -= bw + 8.0 * k;
                }
                let name_px = STAT_NAME_PX * k;
                let color = if s.highlight { OK } else { TEXT };
                fonts.draw(&mut pixmap, &s.name, (value_right + 10.0 * k, cy + name_px * 0.36), name_px, right, color);
            }
            Line::Chips { label, good, chips } => {
                let label = label.to_uppercase();
                let chip_px = CHIP_PX * k;
                let label_w = fonts.width(&label, chip_px);
                let row_h = (CHIP_H + 5.0) * k;
                let first_cy = y + 1.0 * k + CHIP_H * k / 2.0;
                fonts.draw(&mut pixmap, &label, (pad, first_cy + chip_px * 0.36), chip_px, max_x, if *good { OK } else { BAD });
                for ((text, matched), (row, x, w)) in chips.iter().zip(chip_rows(fonts, label_w, chips, inner, k)) {
                    let (cx, cy) = (pad + x, first_cy + row as f32 * row_h);
                    let rect = (cx, cy - CHIP_H * k / 2.0, w, CHIP_H * k);
                    fill_rect(&mut pixmap, rect, 4.0 * k, if *matched { CHIP_MATCH_BG } else { CHIP_BG });
                    stroke_rect(&mut pixmap, rect, 4.0 * k, if *matched { OK } else { CHIP_BORDER });
                    fonts.draw(&mut pixmap, text, (cx + 8.0 * k, cy + chip_px * 0.36), chip_px, cx + w, if *matched { OK } else { CHIP_TEXT });
                }
            }
            Line::Cards(cards) => {
                let (w, gap) = (CARD_W * k, CARD_GAP * k);
                for (i, card) in cards.iter().enumerate() {
                    draw_card(&mut pixmap, fonts, card, (pad + i as f32 * (w + gap), y, w, h - 1.0 * k), k);
                }
            }
            Line::Gap => {}
        }
        y += h;
    }
    Some(pixmap)
}

/// Premultiplied RGBA to premultiplied B, G, R, A byte order (Wayland
/// ARGB8888, X11 32-bit visuals, Windows DIBs).
#[cfg(any(target_os = "linux", windows))]
pub fn to_bgra(pixmap: &Pixmap) -> Vec<u8> {
    let mut out = pixmap.data().to_vec();
    out.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn barlow() -> Fonts {
        Fonts::new(&[include_bytes!("../../../../assets/fonts/barlow-latin-600-normal.ttf")])
    }

    #[test]
    fn the_width_is_the_same_whatever_is_shown() {
        use crate::overlay::Line;
        let short = Panel { title: "T".into(), lines: vec!["a".into()] };
        let long = Panel {
            title: "T".into(),
            lines: vec![
                "word ".repeat(200).as_str().into(),
                Line::Chips { label: "Good".into(), good: true, chips: (0..40).map(|i| (format!("Chip {i}"), false)).collect() },
            ],
        };
        let fonts = barlow();
        let (a, b) = (render(&short, &fonts, 1.0, false).unwrap(), render(&long, &fonts, 1.0, false).unwrap());
        assert_eq!((a.width(), b.width()), (WIDTH as u32, WIDTH as u32));
        // Long text and many chips wrap: the panel grows down instead.
        assert!(b.height() > 200);
        assert_eq!(render(&long, &fonts, 2.0, false).unwrap().width(), (WIDTH * 2.0) as u32);
    }

    #[test]
    fn stat_rows_are_tinted_green_and_red() {
        use crate::overlay::{Badge, Line, StatLine};
        let green = [74, 222, 128, 255];
        let stat = |curse| {
            Line::Stat(StatLine {
                value: "+120.5%".into(),
                name: "Critical Chance".into(),
                curse,
                dot: green,
                highlight: !curse,
                grade: Some(Badge { text: "A".into(), color: green }),
                quality: Some("x1.07".into()),
            })
        };
        let panel = Panel {
            title: "Braton Crita-visicron".into(),
            lines: vec![Line::Heading { text: "Current".into(), accent: false, badges: vec![] }, stat(false), stat(true)],
        };
        let pixmap = render(&panel, &barlow(), 1.0, false).unwrap();
        // Sampled left of the dot.
        let row = |y: f32| pixmap.pixel((PAD - 3.0) as u32, y as u32).unwrap();
        let top = PAD + TITLE_PX + GAP * 2.0 + HEADING_H;
        let (buff, curse) = (row(top + STAT_H / 2.0), row(top + STAT_H * 1.5));
        assert!(buff.green() > buff.red() && curse.red() > curse.green());
    }

    #[test]
    fn draws_a_panel_without_fonts() {
        let panel = Panel { title: "Scanning".into(), lines: vec!["one".into(), "two".into()] };
        let pixmap = render(&panel, &Fonts::new(&[]), 1.0, false).unwrap();
        assert!(pixmap.width() >= 160);
        // Inside the panel is the background colour, outside the rounded corner is clear.
        let mid = pixmap.pixel(pixmap.width() / 2, pixmap.height() / 2).unwrap();
        assert_eq!(mid.alpha(), BACKGROUND[3]);
        assert_eq!(pixmap.pixel(0, 0).unwrap().alpha(), 0);
    }

    #[test]
    fn scales_the_whole_panel() {
        let panel = Panel { title: "Scanning".into(), lines: vec!["one".into(), "two".into()] };
        let small = render(&panel, &Fonts::new(&[]), 1.0, false).unwrap();
        let big = render(&panel, &Fonts::new(&[]), 2.0, true).unwrap();
        assert_eq!(big.width(), small.width() * 2);
        assert!(big.height().abs_diff(small.height() * 2) <= 1);
    }

    #[test]
    fn a_panel_of_cards_is_as_wide_as_its_cards() {
        use crate::overlay::{Card, Line};
        let card = |name: &str| Card { label: "Slot".into(), name: name.into(), values: vec![("14p".into(), TEXT)], markers: vec![], best: false };
        let panel = |n: usize| Panel { title: "Relic rewards".into(), lines: vec![Line::Cards((0..n).map(|i| card(&format!("Part {i}"))).collect())] };
        let fonts = barlow();
        let widths: Vec<u32> = (1..=4).map(|n| render(&panel(n), &fonts, 1.0, false).unwrap().width()).collect();
        assert_eq!(widths[0], (PAD * 2.0 + CARD_W) as u32);
        // Each card adds its width and a gap.
        assert!(widths.windows(2).all(|w| w[1] - w[0] == (CARD_W + CARD_GAP) as u32), "{widths:?}");
        // No cards yet: room for one.
        assert_eq!(render(&panel(0), &fonts, 1.0, false).unwrap().width(), widths[0]);
    }
}
