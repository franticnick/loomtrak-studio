//! Theme-mapped color palette and `ProFont Bold` (MIT) typography
//! for LoomTrak Studio's native real-resolution `egui` UI.

use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Visuals};

use crate::ui::fb::{
    BLACK, BLUE, CURSOR_BG, CYAN, DGRAY, GREEN, LCYAN, LGRAY, LGREEN, LMAGENTA, LRED, MAGENTA,
    PANEL_BG, PANEL_BG2, PANEL_HEAD, PANEL_LINE, PANEL_LINE_DIM, PLAY_BG, PLAY_ROW_BG, RED,
    SCOPE_BG, SELECT_BG, WHITE, YELLOW,
};
use crate::ui::shared::{
    group_accent as classic_group_accent_hex, pattern_color as classic_pattern_color_hex,
    ADJ_BAR_ROW_BG, ADJ_BEAT_ROW_BG, BAR_ROW_BG, BEAT_ROW_BG, CURSOR_ROW_BG, LANE_EVEN_TINT,
    PLAY_GLOW_COLOR,
};
use crate::ui::theme::Theme;

pub const FONT_MONO: &[u8] = include_bytes!("../../assets/fonts/ProFont-Bold.ttf");

pub const FAMILY_UI_BOLD: &str = "profont-bold-ui";

#[inline]
pub fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb(
        ((hex >> 16) & 0xFF) as u8,
        ((hex >> 8) & 0xFF) as u8,
        (hex & 0xFF) as u8,
    )
}

/// Convert a classic LoomTrak Studio RGB constant into a theme-mapped `Color32`.
#[inline]
pub fn mapped(theme: Theme, hex: u32) -> Color32 {
    rgb(theme.map_color(hex))
}

/// Convert a classic LoomTrak Studio group index into its theme-mapped `v1.1.3` accent color.
#[inline]
pub fn classic_group_accent(theme: Theme, gi: usize) -> Color32 {
    mapped(theme, classic_group_accent_hex(gi))
}

/// Convert a classic LoomTrak Studio pattern index into its theme-mapped `v1.1.3` color.
#[inline]
pub fn classic_pattern_color(theme: Theme, idx: usize) -> Color32 {
    mapped(theme, classic_pattern_color_hex(idx))
}

/// Snap a logical coordinate to the nearest whole physical pixel.
#[inline]
pub fn snap_px(v: f32, ppp: f32) -> f32 {
    let ppp = ppp.max(0.5);
    (v * ppp).round() / ppp
}

/// Snap a rectangle's edges to whole physical pixels for razor-sharp 1px lines.
#[inline]
pub fn snap_rect(r: egui::Rect, ppp: f32) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(snap_px(r.min.x, ppp), snap_px(r.min.y, ppp)),
        egui::pos2(snap_px(r.max.x, ppp), snap_px(r.max.y, ppp)),
    )
}

/// Blend two `Color32` colors in sRGB (`t` in `0.0..=1.0`).
#[inline]
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    Color32::from_rgb(
        (a.r() as f32 * inv + b.r() as f32 * t).round() as u8,
        (a.g() as f32 * inv + b.g() as f32 * t).round() as u8,
        (a.b() as f32 * inv + b.b() as f32 * t).round() as u8,
    )
}

/// Theme-resolved palette matching LoomTrak Studio's look across all 10 themes.
#[derive(Clone, Copy)]
pub struct Palette {
    pub is_light: bool,
    pub bg: Color32,
    pub panel_bg: Color32,
    pub panel_bg2: Color32,
    pub panel_head: Color32,
    pub panel_line: Color32,
    pub panel_line_dim: Color32,
    pub scope_bg: Color32,
    pub top_bar_bg: Color32,
    pub btn_bg: Color32,
    pub btn_bg_hover: Color32,
    pub btn_bg_active: Color32,
    pub btn_hi: Color32,
    pub btn_lo: Color32,
    pub select_bg: Color32,
    pub cursor_bg: Color32,
    pub cursor_row_bg: Color32,
    pub play_bg: Color32,
    pub play_row_bg: Color32,
    pub play_glow: Color32,
    pub row_even: Color32,
    pub row_odd: Color32,
    pub row_beat: Color32,
    pub row_bar: Color32,
    pub adj_beat_row_bg: Color32,
    pub adj_bar_row_bg: Color32,
    pub lane_even_tint: Color32,
    pub lane_alt: Color32,
    pub white: Color32,
    pub lgray: Color32,
    pub dgray: Color32,
    pub yellow: Color32,
    pub lcyan: Color32,
    pub cyan: Color32,
    pub lgreen: Color32,
    pub green: Color32,
    pub lred: Color32,
    pub red: Color32,
    pub lmagenta: Color32,
    pub magenta: Color32,
    pub lblue: Color32,
    pub blue: Color32,
    pub black: Color32,
}

impl Palette {
    pub fn from_theme(theme: Theme) -> Self {
        if theme == Theme::PaperLight {
            return Self {
                is_light: true,
                bg: rgb(0xF4F1EA),
                panel_bg: rgb(0xF4F1EA),
                panel_bg2: rgb(0xE8E5DD),
                panel_head: rgb(0xE4E0D6),
                panel_line: rgb(0xB8B1A4),
                panel_line_dim: rgb(0xCFC9BC),
                scope_bg: rgb(0xFAF8F3),
                top_bar_bg: rgb(0xEAE6DD),
                btn_bg: rgb(0xE6E2D8),
                btn_bg_hover: rgb(0xDCD7CC),
                btn_bg_active: rgb(0xF0E2DA),
                btn_hi: rgb(0x9E978B),
                btn_lo: rgb(0xC7C1B5),
                select_bg: rgb(0xD5E3EB),
                cursor_bg: rgb(0xEAD6C5),
                cursor_row_bg: rgb(0xECE7DD),
                play_bg: rgb(0xEFD4C4),
                play_row_bg: rgb(0xF2E2D8),
                play_glow: rgb(0xB84A14),
                row_even: rgb(0xF4F1EA),
                row_odd: rgb(0xEFECE4),
                row_beat: rgb(0xEAE5DA),
                row_bar: rgb(0xDFD9CC),
                adj_beat_row_bg: rgb(0xECE8DF),
                adj_bar_row_bg: rgb(0xE3DDD2),
                lane_even_tint: rgb(0xEBE7DE),
                lane_alt: rgb(0xEDE9E0),
                white: rgb(0x1F1F1D),
                lgray: rgb(0x32302C),
                dgray: rgb(0x756F65),
                yellow: rgb(0xB84A14),
                lcyan: rgb(0x0B5E86),
                cyan: rgb(0x1B7299),
                lgreen: rgb(0x22683A),
                green: rgb(0x2E7D47),
                lred: rgb(0xA8261E),
                red: rgb(0xB83229),
                lmagenta: rgb(0x7B3268),
                magenta: rgb(0x8C3D77),
                lblue: rgb(0x1A5A8A),
                blue: rgb(0x336C96),
                // `pal.black` is the semantic deepest background/recess color
                // (matching `Theme::map_color(0)`), so on Paper Light it is the
                // warm ivory canvas rather than ink black.
                black: rgb(0xF4F1EA),
            };
        }
        let m = |c: u32| mapped(theme, c);
        let bg = rgb(theme.bg_color());
        let panel_bg = m(PANEL_BG);
        let panel_bg2 = m(PANEL_BG2);
        let panel_line = m(PANEL_LINE);
        let lcyan = m(LCYAN);
        let btn_bg = mix(panel_bg, m(BLUE), 0.36);
        let btn_bg_hover = mix(panel_bg, m(BLUE), 0.58);
        let btn_bg_active = m(PANEL_HEAD);
        Self {
            is_light: false,
            bg,
            panel_bg,
            panel_bg2,
            panel_head: m(PANEL_HEAD),
            panel_line,
            panel_line_dim: m(PANEL_LINE_DIM),
            scope_bg: m(SCOPE_BG),
            top_bar_bg: m(0x00002A),
            btn_bg,
            btn_bg_hover,
            btn_bg_active,
            btn_hi: mix(panel_line, m(WHITE), 0.25),
            btn_lo: mix(panel_bg, m(BLACK), 0.45),
            select_bg: m(SELECT_BG),
            cursor_bg: m(CURSOR_BG),
            cursor_row_bg: m(CURSOR_ROW_BG),
            play_bg: m(PLAY_BG),
            play_row_bg: m(PLAY_ROW_BG),
            play_glow: m(PLAY_GLOW_COLOR),
            row_even: panel_bg,
            row_odd: mix(panel_bg, panel_bg2, 0.35),
            row_beat: m(BEAT_ROW_BG),
            row_bar: m(BAR_ROW_BG),
            adj_beat_row_bg: m(ADJ_BEAT_ROW_BG),
            adj_bar_row_bg: m(ADJ_BAR_ROW_BG),
            lane_even_tint: m(LANE_EVEN_TINT),
            lane_alt: mix(panel_bg, m(WHITE), 0.03),
            white: m(WHITE),
            lgray: m(LGRAY),
            dgray: m(DGRAY),
            yellow: m(YELLOW),
            lcyan,
            cyan: m(CYAN),
            lgreen: m(LGREEN),
            green: m(GREEN),
            lred: m(LRED),
            red: m(RED),
            lmagenta: m(LMAGENTA),
            magenta: m(MAGENTA),
            lblue: m(0x5555FF),
            blue: m(BLUE),
            black: m(BLACK),
        }
    }
}

/// Scale factor for the native GPU UI (+15% over `v1.1.3` density).
pub const FONT_SCALE: f32 = 1.15;

/// UI font (`ProFont Bold`, MIT) for labels, prose, and help.
#[inline]
pub fn font_ui(size: f32) -> FontId {
    FontId::proportional(size * FONT_SCALE)
}

/// UI header/button font (`ProFont Bold`, MIT) for titles, tabs, and buttons.
#[inline]
pub fn font_ui_bold(size: f32) -> FontId {
    FontId::new(size * FONT_SCALE, FontFamily::Name(FAMILY_UI_BOLD.into()))
}

/// Monospace font (`ProFont Bold`, MIT) for aligned grids & numeric readouts.
#[inline]
pub fn font_mono(size: f32) -> FontId {
    FontId::monospace(size * FONT_SCALE)
}

/// Register `ProFont Bold` (MIT) across all font families inside `egui::Context`,
/// keeping default `egui` glyphs as fallbacks for Unicode arrows/symbols.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "profont-bold".into(),
        std::sync::Arc::new(FontData::from_static(FONT_MONO)),
    );

    let prop = fonts.families.entry(FontFamily::Proportional).or_default();
    prop.insert(0, "profont-bold".into());

    let bold_family = FontFamily::Name(FAMILY_UI_BOLD.into());
    let mut bold_list = vec!["profont-bold".into()];
    bold_list.extend(prop.iter().skip(1).cloned());
    fonts.families.insert(bold_family, bold_list);

    let mono = fonts.families.entry(FontFamily::Monospace).or_default();
    mono.insert(0, "profont-bold".into());

    ctx.set_fonts(fonts);
}

/// Unified layout & spacing tokens scaled from the window height factor `sc`.
#[derive(Clone, Copy, Debug)]
pub struct Tokens {
    pub pad_sm: f32,
    pub pad_md: f32,
    pub pad_lg: f32,
    pub gap: f32,
    pub row_h: f32,
    pub btn_h: f32,
    pub hdr_h: f32,
    pub line_h_prose: f32,
}

impl Tokens {
    pub fn from_scale(sc: f32) -> Self {
        Self {
            pad_sm: (4.0 * sc).round().max(3.0),
            pad_md: (8.0 * sc).round().max(6.0),
            pad_lg: (12.0 * sc).round().max(9.0),
            gap: (4.0 * sc).round().max(3.0),
            row_h: (19.0 * sc).clamp(16.0, 24.0).round(),
            btn_h: (21.0 * sc).clamp(18.0, 26.0).round(),
            hdr_h: (22.0 * sc).clamp(19.0, 26.0).round(),
            line_h_prose: (14.5 * sc).clamp(12.5, 18.0),
        }
    }
}

impl Palette {
    /// 4-level semantic contrast tiers derived from the active theme.
    #[inline]
    pub fn text_primary(&self) -> Color32 {
        self.white
    }

    #[inline]
    pub fn text_secondary(&self) -> Color32 {
        self.lgray
    }

    #[inline]
    pub fn text_muted(&self) -> Color32 {
        mix(self.lgray, self.panel_bg, 0.48)
    }

    #[inline]
    pub fn border_subtle(&self) -> Color32 {
        mix(self.panel_line_dim, self.panel_bg, 0.42)
    }

    #[inline]
    pub fn surface_inset(&self) -> Color32 {
        if self.is_light {
            mix(self.scope_bg, self.panel_bg2, 0.45)
        } else {
            mix(self.scope_bg, self.black, 0.25)
        }
    }
}

/// Apply crisp zero-rounding LoomTrak Studio visuals to `egui::Context`.
pub fn apply_visuals(ctx: &egui::Context, p: &Palette) {
    let mut v = if p.is_light {
        Visuals::light()
    } else {
        Visuals::dark()
    };
    v.override_text_color = Some(p.lgray);
    v.panel_fill = p.panel_bg;
    v.window_fill = p.panel_bg;
    v.extreme_bg_color = p.scope_bg;
    v.faint_bg_color = p.panel_bg2;
    v.selection.bg_fill = p.select_bg;
    v.selection.stroke = egui::Stroke::new(1.0_f32, p.lcyan);
    v.window_corner_radius = egui::CornerRadius::ZERO;
    v.menu_corner_radius = egui::CornerRadius::ZERO;
    v.widgets.noninteractive.corner_radius = egui::CornerRadius::ZERO;
    v.widgets.inactive.corner_radius = egui::CornerRadius::ZERO;
    v.widgets.hovered.corner_radius = egui::CornerRadius::ZERO;
    v.widgets.active.corner_radius = egui::CornerRadius::ZERO;
    v.widgets.open.corner_radius = egui::CornerRadius::ZERO;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, p.panel_line);
    v.widgets.inactive.bg_fill = p.btn_bg;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, p.btn_hi);
    v.widgets.hovered.bg_fill = p.btn_bg_hover;
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, p.yellow);
    v.widgets.active.bg_fill = p.btn_bg_active;
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, p.white);
    // Keep scrollbar aesthetics aligned with the sharp hardware tracker theme.
    v.window_shadow = egui::epaint::Shadow {
        offset: [4, 4],
        blur: 0,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(0, 0, 0, if p.is_light { 36 } else { 140 }),
    };
    ctx.set_visuals(v);

    ctx.all_styles_mut(|s| {
        s.spacing.scroll = egui::style::ScrollStyle {
            floating: false,
            bar_width: 9.0,
            handle_min_length: 18.0,
            bar_inner_margin: 1.0,
            bar_outer_margin: 1.0,
            floating_width: 9.0,
            floating_allocated_width: 9.0,
            foreground_color: false,
            dormant_background_opacity: 1.0,
            active_background_opacity: 1.0,
            interact_background_opacity: 1.0,
            dormant_handle_opacity: 0.85,
            active_handle_opacity: 1.0,
            interact_handle_opacity: 1.0,
            ..Default::default()
        };
    });
}
