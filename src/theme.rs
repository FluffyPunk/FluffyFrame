//! Design system (original: `src/styles/tokens.css`, `src/lib/theme/*`,
//! `src/config/themePresets.ts`).
//!
//! Colors come from the active [`Palette`] (one of the original's 16 presets) and
//! are read through the accessor functions below, so switching preset restyles
//! every view on the next frame. Fonts are the bundled Rajdhani and Barlow (OFL),
//! with Latin Extended, Cyrillic and CJK fallbacks for the translations.
#![allow(non_snake_case)]

use std::sync::{Arc, RwLock};

use egui::{Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke, TextStyle, Visuals};

use crate::theme_presets;

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg_deep: Color32,
    pub bg_base: Color32,
    pub bg_surface: Color32,
    pub bg_raised: Color32,
    pub bg_hover: Color32,
    pub accent: Color32,
    pub accent_dim: Color32,
    pub accent_bright: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub info: Color32,
    pub border: Color32,
    pub border_strong: Color32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corners {
    Sharp,
    #[default]
    Soft,
    Round,
}

struct Active {
    palette: Palette,
    light: bool,
    corners: Corners,
}

static ACTIVE: RwLock<Option<Active>> = RwLock::new(None);

fn with<R>(f: impl FnOnce(&Active) -> R) -> R {
    let guard = ACTIVE.read().unwrap();
    match guard.as_ref() {
        Some(a) => f(a),
        None => {
            let (_, _, palette, light) = theme_presets::presets()[0];
            f(&Active { palette, light, corners: Corners::Soft })
        }
    }
}

fn p() -> Palette {
    with(|a| a.palette)
}

pub fn is_light() -> bool {
    with(|a| a.light)
}

// Surfaces
pub fn BG_DEEP() -> Color32 {
    p().bg_deep
}
pub fn BG_BASE() -> Color32 {
    p().bg_base
}
pub fn BG_SURFACE() -> Color32 {
    p().bg_surface
}
pub fn BG_RAISED() -> Color32 {
    p().bg_raised
}
pub fn BG_HOVER() -> Color32 {
    p().bg_hover
}
/// Card image well: between deep and surface.
pub fn BG_WELL() -> Color32 {
    mix(p().bg_deep, p().bg_surface, 0.5)
}
/// Sidebar: between deep and base.
pub fn BG_SIDEBAR() -> Color32 {
    mix(p().bg_deep, p().bg_surface, 0.35)
}
/// Pop-ups, menus, tooltips and modals. The glass presets' surface is translucent, and with no
/// backdrop blur (the original's `blur()`) the page underneath would read through the text, so
/// floating layers get the surface as it looks on the page, made opaque.
pub fn BG_POPUP() -> Color32 {
    solid(p().bg_surface)
}

// Accent
pub fn ACCENT() -> Color32 {
    p().accent
}
pub fn ACCENT_DIM() -> Color32 {
    p().accent_dim
}
pub fn ACCENT_BRIGHT() -> Color32 {
    p().accent_bright
}

// Text
pub fn TEXT() -> Color32 {
    p().text_primary
}
pub fn TEXT_SECONDARY() -> Color32 {
    p().text_secondary
}
pub fn TEXT_MUTED() -> Color32 {
    p().text_muted
}
pub fn TEXT_ON_ACCENT() -> Color32 {
    if luminance(p().accent) > 0.55 { Color32::from_rgb(0x12, 0x15, 0x1a) } else { Color32::WHITE }
}

// Status
pub fn POSITIVE() -> Color32 {
    p().success
}
pub fn WARNING() -> Color32 {
    p().warning
}
pub fn NEGATIVE() -> Color32 {
    p().danger
}
pub fn INFO() -> Color32 {
    p().info
}

// Borders
pub fn BORDER() -> Color32 {
    p().border
}
pub fn BORDER_STRONG() -> Color32 {
    p().border_strong
}
pub fn BORDER_SUBTLE() -> Color32 {
    if is_light() { alpha(Color32::BLACK, 0.12) } else { alpha(Color32::WHITE, 0.12) }
}

// Relic eras (fixed, as in the original tokens).
pub const RELIC_LITH: Color32 = Color32::from_rgb(0x9c, 0xa3, 0xaf);
pub const RELIC_MESO: Color32 = Color32::from_rgb(0xf5, 0x9e, 0x0b);
pub const RELIC_NEO: Color32 = Color32::from_rgb(0x60, 0xa5, 0xfa);
pub const RELIC_AXI: Color32 = Color32::from_rgb(0xef, 0x44, 0x44);
pub const RELIC_REQUIEM: Color32 = Color32::from_rgb(0xa8, 0x55, 0xf7);

// Rarity frames for reward tiles.
pub const RARITY_COMMON: Color32 = Color32::from_rgb(0x8a, 0x5a, 0x3c);
pub const RARITY_UNCOMMON: Color32 = Color32::from_rgb(0xa8, 0xb0, 0xbc);
pub const RARITY_RARE: Color32 = Color32::from_rgb(0xd4, 0xa8, 0x43);

fn radius(base: u8) -> u8 {
    match with(|a| a.corners) {
        Corners::Sharp => base / 3,
        Corners::Soft => base,
        Corners::Round => base + base / 2 + 2,
    }
}
pub fn RADIUS_SM() -> u8 {
    radius(4)
}
pub fn RADIUS_MD() -> u8 {
    radius(7)
}
pub fn RADIUS_LG() -> u8 {
    radius(10)
}

/// Rajdhani 400: underline tabs.
pub fn display_light() -> FontFamily {
    FontFamily::Name("display-light".into())
}
/// Rajdhani 500: sidebar, chips, labels.
pub fn display() -> FontFamily {
    FontFamily::Name("display".into())
}
/// Rajdhani 600: page titles, card titles, buttons.
pub fn display_bold() -> FontFamily {
    FontFamily::Name("display-bold".into())
}
pub fn body_strong() -> FontFamily {
    FontFamily::Name("body-strong".into())
}

pub fn era_color(tier: &str) -> Color32 {
    match tier {
        "Lith" => RELIC_LITH,
        "Meso" => RELIC_MESO,
        "Neo" => RELIC_NEO,
        "Axi" => RELIC_AXI,
        "Requiem" | "Omnia" => RELIC_REQUIEM,
        _ => TEXT_MUTED(),
    }
}

pub fn faction_color(faction: &str) -> Color32 {
    match faction {
        "Grineer" => Color32::from_rgb(0xef, 0x44, 0x44),
        "Corpus" => Color32::from_rgb(0x60, 0xa5, 0xfa),
        "Infested" => Color32::from_rgb(0x4a, 0xde, 0x80),
        "Corrupted" | "Orokin" => Color32::from_rgb(0xf5, 0xc5, 0x42),
        "Sentient" => Color32::from_rgb(0xc0, 0x84, 0xfc),
        _ => TEXT_MUTED(),
    }
}

/// `color` at `alpha` (0..1) over transparent.
pub fn alpha(color: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (a * color.a() as f32) as u8)
}

/// `color` as it shows over the page background (`bg_base`, opaque in every preset), made opaque:
/// what a translucent glass fill looks like on the page, for layers drawn over other content.
pub fn solid(color: Color32) -> Color32 {
    let base = p().bg_base;
    let rest = 1.0 - color.a() as f32 / 255.0;
    // Color32 is premultiplied, so this is "color over base".
    let over = |c: u8, b: u8| (c as f32 + b as f32 * rest).round().min(255.0) as u8;
    Color32::from_rgb(over(color.r(), base.r()), over(color.g(), base.g()), over(color.b(), base.b()))
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn luminance(c: Color32) -> f32 {
    (0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32) / 255.0
}

const BARLOW_600: &[u8] = include_bytes!("../assets/fonts/barlow-latin-600-normal.ttf");
const BARLOW_EXT_600: &[u8] = include_bytes!("../assets/fonts/barlow-latin-ext-600.ttf");
const GOLOS_600: &[u8] = include_bytes!("../assets/fonts/golos-cyrillic-600.ttf");

/// One Noto Sans per CJK locale, cut down to the characters its locale file uses
/// (`assets/fonts/subset_fonts.py`), in a single weight to keep the binary small.
const CJK: [(&str, &[u8]); 4] = [
    ("ja", include_bytes!("../assets/fonts/noto-sans-ja-400.ttf")),
    ("ko", include_bytes!("../assets/fonts/noto-sans-ko-400.ttf")),
    ("zh-Hans", include_bytes!("../assets/fonts/noto-sans-zh-hans-400.ttf")),
    ("zh-Hant", include_bytes!("../assets/fonts/noto-sans-zh-hant-400.ttf")),
];

/// The CJK fonts with `locale`'s own first: the Chinese and Japanese ones share
/// many Han characters, drawn the way each region writes them.
fn cjk_fonts(locale: &str) -> impl Iterator<Item = (&'static str, &'static [u8])> {
    let own = CJK.iter().filter(move |(code, _)| *code == locale);
    own.chain(CJK.iter().filter(move |(code, _)| *code != locale)).copied()
}

/// Switches the interface language: its strings and the order of its fonts.
pub fn apply_language(ctx: &Context, locale: &str) {
    crate::i18n::set_locale(locale);
    ctx.set_fonts(fonts(locale));
}

/// Drops the game text `locale`'s fonts can't draw in every family, so it shows
/// in English rather than as boxes: the CJK fonts hold only the characters their
/// locale files and the script's common set use (see `subset_fonts.py`).
pub fn keep_drawable(locale: &str, text: &mut fluffyframe_core::services::wfcd_text::GameText) {
    use ab_glyph::Font;
    let defs = fonts(locale);
    let chains: Vec<Vec<ab_glyph::FontRef>> = defs
        .families
        .values()
        .map(|chain| {
            chain
                .iter()
                .filter_map(|name| {
                    let data = defs.font_data.get(name)?;
                    ab_glyph::FontRef::try_from_slice_and_index((*data.font).as_ref(), data.index).ok()
                })
                .collect()
        })
        .collect();
    let drawable = |c: char| c.is_control() || chains.iter().all(|faces| faces.iter().any(|f| f.glyph_id(c).0 != 0));
    text.retain(|_, t| t.chars().all(drawable));
}

/// The overlay's fonts, tried in order per character (Latin, Cyrillic, then the
/// current language's CJK font first).
pub fn overlay_fonts() -> Vec<&'static [u8]> {
    let mut v = vec![BARLOW_600, BARLOW_EXT_600, GOLOS_600];
    v.extend(cjk_fonts(crate::i18n::current_code()).map(|(_, bytes)| bytes));
    v
}

fn fonts(locale: &str) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let add = |fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    };
    // The original's weights. The Rajdhani files carry its `letter-spacing: .03em`
    // in their advance widths, since egui has no global letter spacing.
    add(&mut fonts, "barlow-400", include_bytes!("../assets/fonts/barlow-latin-400-normal.ttf"));
    add(&mut fonts, "barlow-600", BARLOW_600);
    add(&mut fonts, "rajdhani-400", include_bytes!("../assets/fonts/rajdhani-latin-400-normal.ttf"));
    add(&mut fonts, "rajdhani-500", include_bytes!("../assets/fonts/rajdhani-latin-500-normal.ttf"));
    add(&mut fonts, "rajdhani-600", include_bytes!("../assets/fonts/rajdhani-latin-600-normal.ttf"));
    // Latin Extended (Polish, Turkish…), which the Latin files above lack: the same
    // families, cut down to that block, Rajdhani with the same letter spacing.
    add(&mut fonts, "barlow-ext-400", include_bytes!("../assets/fonts/barlow-latin-ext-400.ttf"));
    add(&mut fonts, "barlow-ext-600", BARLOW_EXT_600);
    add(&mut fonts, "rajdhani-ext-400", include_bytes!("../assets/fonts/rajdhani-latin-ext-400.ttf"));
    add(&mut fonts, "rajdhani-ext-500", include_bytes!("../assets/fonts/rajdhani-latin-ext-500.ttf"));
    add(&mut fonts, "rajdhani-ext-600", include_bytes!("../assets/fonts/rajdhani-latin-ext-600.ttf"));
    // Cyrillic, which Barlow and Rajdhani lack (Ukrainian UI): Golos Text behind
    // Barlow, Exo 2 behind Rajdhani, cut down to the Cyrillic block.
    add(&mut fonts, "golos-400", include_bytes!("../assets/fonts/golos-cyrillic-400.ttf"));
    add(&mut fonts, "golos-600", GOLOS_600);
    add(&mut fonts, "exo2-400", include_bytes!("../assets/fonts/exo2-cyrillic-400.ttf"));
    add(&mut fonts, "exo2-500", include_bytes!("../assets/fonts/exo2-cyrillic-500.ttf"));
    add(&mut fonts, "exo2-600", include_bytes!("../assets/fonts/exo2-cyrillic-600.ttf"));
    let cjk: Vec<String> = cjk_fonts(locale)
        .map(|(code, bytes)| {
            let name = format!("noto-{code}");
            add(&mut fonts, &name, bytes);
            name
        })
        .collect();

    // Keep egui's defaults behind ours for symbols and emoji.
    let fallbacks = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let with_fallbacks = |first: &str, ext: &str, cyrillic: &str| {
        let mut v = vec![first.to_string(), ext.to_string(), cyrillic.to_string()];
        v.extend(cjk.iter().cloned());
        v.extend(fallbacks.iter().cloned());
        v
    };
    fonts.families.insert(FontFamily::Proportional, with_fallbacks("barlow-400", "barlow-ext-400", "golos-400"));
    fonts.families.insert(body_strong(), with_fallbacks("barlow-600", "barlow-ext-600", "golos-600"));
    fonts.families.insert(display_light(), with_fallbacks("rajdhani-400", "rajdhani-ext-400", "exo2-400"));
    fonts.families.insert(display(), with_fallbacks("rajdhani-500", "rajdhani-ext-500", "exo2-500"));
    fonts.families.insert(display_bold(), with_fallbacks("rajdhani-600", "rajdhani-ext-600", "exo2-600"));
    // egui's monospace font has Latin and Cyrillic but no CJK.
    fonts.families.entry(FontFamily::Monospace).or_default().extend(cjk);
    fonts
}

fn visuals(light: bool) -> Visuals {
    let mut v = if light { Visuals::light() } else { Visuals::dark() };
    let r = CornerRadius::same(RADIUS_MD());
    v.panel_fill = BG_BASE();
    v.window_fill = BG_POPUP();
    v.window_stroke = Stroke::new(1.0, BORDER_STRONG());
    v.window_corner_radius = CornerRadius::same(RADIUS_LG());
    v.extreme_bg_color = BG_RAISED();
    v.faint_bg_color = mix(BG_SURFACE(), BG_RAISED(), 0.5);
    v.code_bg_color = BG_RAISED();
    v.override_text_color = Some(TEXT());
    v.hyperlink_color = ACCENT();
    v.selection.bg_fill = alpha(ACCENT(), 0.28);
    v.selection.stroke = Stroke::new(1.0, ACCENT());
    v.warn_fg_color = WARNING();
    v.error_fg_color = NEGATIVE();

    let w = &mut v.widgets;
    for (state, fill, stroke) in [
        (&mut w.noninteractive, BG_SURFACE(), BORDER()),
        (&mut w.inactive, BG_RAISED(), BORDER()),
        (&mut w.hovered, BG_HOVER(), BORDER_STRONG()),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, stroke);
        state.fg_stroke = Stroke::new(1.0, TEXT());
        state.corner_radius = r;
        state.expansion = 0.0;
    }
    w.active.bg_fill = alpha(ACCENT(), 0.25);
    w.active.weak_bg_fill = alpha(ACCENT(), 0.25);
    w.active.bg_stroke = Stroke::new(1.0, ACCENT());
    w.active.fg_stroke = Stroke::new(1.0, ACCENT_BRIGHT());
    w.active.corner_radius = r;
    w.active.expansion = 0.0;
    w.open = w.active;
    v.slider_trailing_fill = true;
    v
}

/// One-time setup: text styles. Fonts follow the language ([`apply_language`]).
pub fn install(ctx: &Context) {
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, FontId::new(25.0, display_bold())),
            (TextStyle::Body, FontId::new(14.5, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(14.5, display_bold())),
            (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(13.5, FontFamily::Monospace)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.interact_size.y = 26.0;
        style.spacing.window_margin = Margin::same(16);
        style.spacing.menu_margin = Margin::same(8);
        style.interaction.selectable_labels = false;
    });
}

/// Activates a preset (unknown ids fall back to Orokin Gold), corner style and zoom.
pub fn apply(ctx: &Context, preset: &str, corners: Corners, scale: f32) {
    let all = theme_presets::presets();
    let (_, _, palette, light) = all.iter().find(|(id, ..)| *id == preset).copied().unwrap_or(all[0]);
    *ACTIVE.write().unwrap() = Some(Active { palette, light, corners });
    let v = visuals(light);
    ctx.set_visuals_of(egui::Theme::Dark, v.clone());
    ctx.set_visuals_of(egui::Theme::Light, v);
    ctx.set_theme(if light { egui::ThemePreference::Light } else { egui::ThemePreference::Dark });
    ctx.set_zoom_factor(scale.clamp(0.6, 2.5));
}

/// (id, label) of every preset, for pickers.
pub fn preset_list() -> Vec<(&'static str, &'static str, Palette)> {
    theme_presets::presets().into_iter().map(|(id, label, p, _)| (id, label, p)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ab_glyph::Font;

    /// Appends the translations to `text` and the English keys to `english`.
    fn strings(value: &serde_json::Value, text: &mut String, english: &mut String) {
        match value {
            serde_json::Value::String(s) => text.push_str(s),
            serde_json::Value::Array(a) => a.iter().for_each(|v| strings(v, text, english)),
            serde_json::Value::Object(m) => m.iter().for_each(|(k, v)| {
                english.push_str(k);
                strings(v, text, english)
            }),
            _ => {}
        }
    }

    /// Floating layers are opaque in every preset, so nothing under a pop-up reads through
    /// the glass presets' translucent surface; the solid presets keep their surface as is.
    #[test]
    fn popups_are_opaque() {
        for (id, _, palette, light) in theme_presets::presets() {
            *ACTIVE.write().unwrap() = Some(Active { palette, light, corners: Corners::Soft });
            assert!(BG_POPUP().is_opaque(), "{id}");
            if palette.bg_surface.is_opaque() {
                assert_eq!(BG_POPUP(), palette.bg_surface, "{id}");
            }
        }
        *ACTIVE.write().unwrap() = None;
    }

    /// Downloaded game text the fonts can't draw is dropped (shown in English);
    /// the common sets the CJK fonts carry for it stay.
    #[test]
    fn game_text_keeps_what_the_fonts_draw() {
        let mut ko: fluffyframe_core::services::wfcd_text::GameText =
            [("Low Energy", "에너지 감소"), ("Rare", "똠")].into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        keep_drawable("ko", &mut ko);
        assert_eq!(ko.len(), 1, "KS X 1001 has no 똠");
        let mut zh: fluffyframe_core::services::wfcd_text::GameText = [("Low Energy".to_string(), "能量减少".to_string())].into();
        keep_drawable("zh-Hans", &mut zh);
        assert_eq!(zh.len(), 1);
        let mut uk: fluffyframe_core::services::wfcd_text::GameText = [("Grineer".to_string(), "Ґрінери".to_string())].into();
        keep_drawable("uk", &mut uk);
        assert_eq!(uk.len(), 1);
    }

    /// Every character a translation brings has a glyph in each font family's
    /// chain, so no language shows boxes where English doesn't (rerun
    /// `assets/fonts/subset_fonts.py` after adding text to a CJK file). Symbols
    /// the English text already uses are its own matter.
    #[test]
    fn locale_text_has_glyphs() {
        for locale in crate::i18n::LOCALES {
            let Some(file) = locale.file else { continue };
            let (mut text, mut english) = (String::new(), String::new());
            strings(&serde_json::from_str(file).unwrap(), &mut text, &mut english);
            let defs = fonts(locale.code);
            for (family, chain) in &defs.families {
                let faces: Vec<_> = chain
                    .iter()
                    .map(|name| {
                        let data = &defs.font_data[name];
                        ab_glyph::FontRef::try_from_slice_and_index((*data.font).as_ref(), data.index).unwrap()
                    })
                    .collect();
                let mut missing: Vec<char> =
                    text.chars().filter(|c| !c.is_control() && !english.contains(*c) && !faces.iter().any(|f| f.glyph_id(*c).0 != 0)).collect();
                missing.sort_unstable();
                missing.dedup();
                assert!(missing.is_empty(), "{} / {family:?}: no glyph for {missing:?}", locale.code);
            }
        }
    }
}
