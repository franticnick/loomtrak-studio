//! Built-in colour theme presets.
//!
//! Themes are original palette interpretations applied to the rendered frame
//! as a 5-bit colour remap LUT. Preset names are neutral colour descriptors;
//! any resemblance to classic machines or trackers is stylistic only. LoomTrak Studio
//! is independent and does not copy any logos, icons, fonts, artwork or UI
//! layouts.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Theme {
    ClassicVga,
    GreenPhosphor,
    AmberPhosphor,
    Cobalt,
    RoyalBlue,
    GraphiteOrange,
    SteelTeal,
    Lagoon,
    HighContrast,
    PaperLight,
    WarmConcrete,
    StudioSlate,
    MidnightPulse,
    NordicMist,
}

pub const ALL_THEMES: [Theme; 14] = [
    Theme::ClassicVga,
    Theme::GreenPhosphor,
    Theme::AmberPhosphor,
    Theme::Cobalt,
    Theme::RoyalBlue,
    Theme::GraphiteOrange,
    Theme::SteelTeal,
    Theme::Lagoon,
    Theme::HighContrast,
    Theme::PaperLight,
    Theme::WarmConcrete,
    Theme::StudioSlate,
    Theme::MidnightPulse,
    Theme::NordicMist,
];

#[derive(Clone, Copy)]
struct Role {
    hue: f32,
    sat: f32,
}

struct Spec {
    bg: u32,
    neutral: Role,
    blue: Role,
    cyan: Role,
    yellow: Role,
    red: Role,
    green: Role,
    magenta: Role,
    lum_scale: f32,
    lum_add: f32,
}

impl Theme {
    pub fn all() -> &'static [Theme] {
        &ALL_THEMES
    }

    pub fn index(self) -> usize {
        match self {
            Theme::ClassicVga => 0,
            Theme::GreenPhosphor => 1,
            Theme::AmberPhosphor => 2,
            Theme::Cobalt => 3,
            Theme::RoyalBlue => 4,
            Theme::GraphiteOrange => 5,
            Theme::SteelTeal => 6,
            Theme::Lagoon => 7,
            Theme::HighContrast => 8,
            Theme::PaperLight => 9,
            Theme::WarmConcrete => 10,
            Theme::StudioSlate => 11,
            Theme::MidnightPulse => 12,
            Theme::NordicMist => 13,
        }
    }

    /// True when this preset uses a light surface with dark ink.
    pub fn is_light(self) -> bool {
        self == Theme::PaperLight
    }

    /// Background colour used for letterboxing in integer-scale mode.
    pub fn bg_color(self) -> u32 {
        self.spec().bg
    }

    /// Short display name for status messages and docs.
    pub fn name(self) -> &'static str {
        match self {
            Theme::ClassicVga => "Classic VGA",
            Theme::GreenPhosphor => "Green Phosphor",
            Theme::AmberPhosphor => "Amber Phosphor",
            Theme::Cobalt => "Cobalt",
            Theme::RoyalBlue => "Royal Blue",
            Theme::GraphiteOrange => "Graphite Orange",
            Theme::SteelTeal => "Steel Teal",
            Theme::Lagoon => "Lagoon",
            Theme::HighContrast => "High Contrast",
            Theme::PaperLight => "Paper Light",
            Theme::WarmConcrete => "Warm Concrete",
            Theme::StudioSlate => "Studio Slate",
            Theme::MidnightPulse => "Midnight Pulse",
            Theme::NordicMist => "Nordic Mist",
        }
    }

    /// Stable identifier used by `--theme` and tests.
    pub fn slug(self) -> &'static str {
        match self {
            Theme::ClassicVga => "classic-vga",
            Theme::GreenPhosphor => "green-phosphor",
            Theme::AmberPhosphor => "amber-phosphor",
            Theme::Cobalt => "cobalt",
            Theme::RoyalBlue => "royal-blue",
            Theme::GraphiteOrange => "graphite-orange",
            Theme::SteelTeal => "steel-teal",
            Theme::Lagoon => "lagoon",
            Theme::HighContrast => "high-contrast",
            Theme::PaperLight => "paper-light",
            Theme::WarmConcrete => "warm-concrete",
            Theme::StudioSlate => "studio-slate",
            Theme::MidnightPulse => "midnight-pulse",
            Theme::NordicMist => "nordic-mist",
        }
    }

    pub fn parse(input: &str) -> Option<Theme> {
        let mut key = String::new();
        for ch in input.chars() {
            if ch.is_ascii_alphanumeric() {
                key.push(ch.to_ascii_lowercase());
            }
        }
        match key.as_str() {
            "classic" | "classicvga" | "vga" => Some(Theme::ClassicVga),
            "green" | "greenphosphor" | "phosphorgreen" => Some(Theme::GreenPhosphor),
            "amber" | "amberphosphor" | "phosphoramber" => Some(Theme::AmberPhosphor),
            "cobalt" | "blue" | "brightblue" => Some(Theme::Cobalt),
            "royal" | "royalblue" => Some(Theme::RoyalBlue),
            "graphite" | "graphiteorange" | "orange" => Some(Theme::GraphiteOrange),
            "steel" | "steelteal" | "teal" => Some(Theme::SteelTeal),
            "lagoon" | "aqua" => Some(Theme::Lagoon),
            "highcontrast" | "hc" | "contrast" | "accessible" => Some(Theme::HighContrast),
            "paper" | "paperlight" | "light" => Some(Theme::PaperLight),
            "warmconcrete" | "concrete" | "warm" => Some(Theme::WarmConcrete),
            "studioslate" | "slate" | "default" => Some(Theme::StudioSlate),
            "midnightpulse" | "pulse" | "midnight" => Some(Theme::MidnightPulse),
            "nordicmist" | "nordic" | "mist" => Some(Theme::NordicMist),
            _ => None,
        }
    }

    pub fn next(self) -> Theme {
        let all = Theme::all();
        all[(self.index() + 1) % all.len()]
    }

    pub fn prev(self) -> Theme {
        let all = Theme::all();
        all[(self.index() + all.len() - 1) % all.len()]
    }

    pub fn is_default(self) -> bool {
        self == Theme::StudioSlate
    }

    /// Map one 0xRRGGBB base UI colour into this theme's palette.
    pub fn map_color(self, rgb: u32) -> u32 {
        if self == Theme::ClassicVga {
            return rgb & 0x00FF_FFFF;
        }
        if self == Theme::PaperLight {
            return map_paper_light(rgb & 0x00FF_FFFF);
        }
        let spec = self.spec();
        let rgb = rgb & 0x00FF_FFFF;
        let r = ((rgb >> 16) & 0xFF) as u8;
        let g = ((rgb >> 8) & 0xFF) as u8;
        let b = (rgb & 0xFF) as u8;
        if rgb == 0 {
            return spec.bg;
        }
        let (h, s, l) = rgb_to_hsl(r, g, b);
        let role = classify(h, s, &spec);
        let mut out_l = (l * spec.lum_scale + spec.lum_add).clamp(0.0, 1.0);
        // Tint near-white text slightly so monochrome themes keep their colour
        // identity while staying high contrast.
        if out_l > 0.965 {
            out_l = 0.95;
        }
        let dark_div = match self {
            Theme::SteelTeal => 0.25,
            _ => 0.22,
        };
        let out_s = if s < 0.17 {
            role.sat
        } else {
            let dark = (l / dark_div).clamp(0.25, 1.0);
            (role.sat * (0.35 + 0.65 * s.clamp(0.0, 1.0)) * dark).clamp(0.0, 1.0)
        };
        hsl_to_rgb(role.hue, out_s, out_l)
    }

    /// Remap every pixel of a rendered 0xRRGGBB frame into this theme.
    pub fn apply_frame(self, px: &mut [u32]) {
        if self == Theme::ClassicVga {
            return;
        }
        let lut = lut_for(self);
        for p in px.iter_mut() {
            let c = *p & 0x00FF_FFFF;
            let idx = (((c >> 19) & 0x1F) << 10) | (((c >> 11) & 0x1F) << 5) | ((c >> 3) & 0x1F);
            *p = lut[idx as usize];
        }
    }

    fn spec(self) -> Spec {
        match self {
            // Identity; never reached by the remap path.
            Theme::ClassicVga => Theme::GreenPhosphor.spec(),
            Theme::GreenPhosphor => Spec {
                bg: 0x000400,
                neutral: Role {
                    hue: 112.0,
                    sat: 0.55,
                },
                blue: Role {
                    hue: 126.0,
                    sat: 0.74,
                },
                cyan: Role {
                    hue: 136.0,
                    sat: 0.78,
                },
                yellow: Role {
                    hue: 50.0,
                    sat: 0.88,
                },
                red: Role {
                    hue: 4.0,
                    sat: 0.88,
                },
                green: Role {
                    hue: 128.0,
                    sat: 0.78,
                },
                magenta: Role {
                    hue: 132.0,
                    sat: 0.64,
                },
                lum_scale: 1.0,
                lum_add: 0.0,
            },
            Theme::AmberPhosphor => Spec {
                bg: 0x080400,
                neutral: Role {
                    hue: 36.0,
                    sat: 0.55,
                },
                blue: Role {
                    hue: 34.0,
                    sat: 0.74,
                },
                cyan: Role {
                    hue: 42.0,
                    sat: 0.78,
                },
                yellow: Role {
                    hue: 50.0,
                    sat: 0.92,
                },
                red: Role {
                    hue: 6.0,
                    sat: 0.90,
                },
                green: Role {
                    hue: 38.0,
                    sat: 0.64,
                },
                magenta: Role {
                    hue: 30.0,
                    sat: 0.62,
                },
                lum_scale: 1.0,
                lum_add: 0.0,
            },
            Theme::Cobalt => Spec {
                bg: 0x0E1019,
                neutral: Role {
                    hue: 220.0,
                    sat: 0.05,
                },
                blue: Role {
                    hue: 238.0,
                    sat: 0.82,
                },
                cyan: Role {
                    hue: 186.0,
                    sat: 0.58,
                },
                yellow: Role {
                    hue: 52.0,
                    sat: 0.86,
                },
                red: Role {
                    hue: 4.0,
                    sat: 0.84,
                },
                green: Role {
                    hue: 132.0,
                    sat: 0.72,
                },
                magenta: Role {
                    hue: 288.0,
                    sat: 0.68,
                },
                lum_scale: 0.96,
                lum_add: 0.068,
            },
            Theme::RoyalBlue => Spec {
                bg: 0x000008,
                neutral: Role {
                    hue: 210.0,
                    sat: 0.06,
                },
                blue: Role {
                    hue: 232.0,
                    sat: 0.95,
                },
                cyan: Role {
                    hue: 188.0,
                    sat: 0.95,
                },
                yellow: Role {
                    hue: 52.0,
                    sat: 0.95,
                },
                red: Role {
                    hue: 2.0,
                    sat: 0.92,
                },
                green: Role {
                    hue: 125.0,
                    sat: 0.85,
                },
                magenta: Role {
                    hue: 300.0,
                    sat: 0.85,
                },
                lum_scale: 1.15,
                lum_add: 0.025,
            },
            Theme::GraphiteOrange => Spec {
                bg: 0x111317,
                neutral: Role {
                    hue: 220.0,
                    sat: 0.04,
                },
                blue: Role {
                    hue: 220.0,
                    sat: 0.34,
                },
                cyan: Role {
                    hue: 205.0,
                    sat: 0.38,
                },
                yellow: Role {
                    hue: 30.0,
                    sat: 0.95,
                },
                red: Role {
                    hue: 2.0,
                    sat: 0.90,
                },
                green: Role {
                    hue: 130.0,
                    sat: 0.75,
                },
                magenta: Role {
                    hue: 290.0,
                    sat: 0.60,
                },
                lum_scale: 0.92,
                lum_add: 0.08,
            },
            Theme::SteelTeal => Spec {
                bg: 0x0E1316,
                neutral: Role {
                    hue: 195.0,
                    sat: 0.08,
                },
                blue: Role {
                    hue: 214.0,
                    sat: 0.38,
                },
                cyan: Role {
                    hue: 178.0,
                    sat: 0.78,
                },
                yellow: Role {
                    hue: 48.0,
                    sat: 0.95,
                },
                red: Role {
                    hue: 355.0,
                    sat: 0.85,
                },
                green: Role {
                    hue: 142.0,
                    sat: 0.82,
                },
                magenta: Role {
                    hue: 285.0,
                    sat: 0.70,
                },
                lum_scale: 0.94,
                lum_add: 0.072,
            },
            Theme::Lagoon => Spec {
                bg: 0x0C1317,
                neutral: Role {
                    hue: 200.0,
                    sat: 0.05,
                },
                blue: Role {
                    hue: 200.0,
                    sat: 0.82,
                },
                cyan: Role {
                    hue: 168.0,
                    sat: 0.88,
                },
                yellow: Role {
                    hue: 55.0,
                    sat: 0.95,
                },
                red: Role {
                    hue: 1.0,
                    sat: 0.90,
                },
                green: Role {
                    hue: 108.0,
                    sat: 0.86,
                },
                magenta: Role {
                    hue: 305.0,
                    sat: 0.75,
                },
                lum_scale: 0.94,
                lum_add: 0.072,
            },
            // Colorblind-safe high-contrast preset: avoids red/green ambiguity
            // by separating warning/muted/active roles across orange/blue/yellow.
            Theme::HighContrast => Spec {
                bg: 0x000000,
                neutral: Role {
                    hue: 220.0,
                    sat: 0.0,
                },
                blue: Role {
                    hue: 210.0,
                    sat: 0.95,
                },
                cyan: Role {
                    hue: 192.0,
                    sat: 0.95,
                },
                yellow: Role {
                    hue: 54.0,
                    sat: 1.0,
                },
                red: Role {
                    hue: 28.0,
                    sat: 1.0,
                },
                green: Role {
                    hue: 195.0,
                    sat: 0.92,
                },
                magenta: Role {
                    hue: 300.0,
                    sat: 0.92,
                },
                lum_scale: 1.25,
                lum_add: 0.04,
            },
            // Warm drafting-paper light preset (mapped directly via `map_paper_light`).
            Theme::PaperLight => Spec {
                bg: 0xF4F1EA,
                neutral: Role {
                    hue: 40.0,
                    sat: 0.14,
                },
                blue: Role {
                    hue: 201.0,
                    sat: 0.72,
                },
                cyan: Role {
                    hue: 200.0,
                    sat: 0.82,
                },
                yellow: Role {
                    hue: 20.0,
                    sat: 0.80,
                },
                red: Role {
                    hue: 4.0,
                    sat: 0.70,
                },
                green: Role {
                    hue: 140.0,
                    sat: 0.50,
                },
                magenta: Role {
                    hue: 315.0,
                    sat: 0.42,
                },
                lum_scale: 1.0,
                lum_add: 0.0,
            },
            // Warm matte charcoal-taupe studio palette with amber-gold highlights.
            Theme::WarmConcrete => Spec {
                bg: 0x151311,
                neutral: Role {
                    hue: 32.0,
                    sat: 0.08,
                },
                blue: Role {
                    hue: 34.0,
                    sat: 0.16,
                },
                cyan: Role {
                    hue: 184.0,
                    sat: 0.42,
                },
                yellow: Role {
                    hue: 36.0,
                    sat: 0.82,
                },
                red: Role {
                    hue: 8.0,
                    sat: 0.78,
                },
                green: Role {
                    hue: 105.0,
                    sat: 0.46,
                },
                magenta: Role {
                    hue: 330.0,
                    sat: 0.48,
                },
                lum_scale: 0.91,
                lum_add: 0.085,
            },
            // Neutral cool-charcoal deck with signal-orange and electric-cyan accents.
            Theme::StudioSlate => Spec {
                bg: 0x121417,
                neutral: Role {
                    hue: 215.0,
                    sat: 0.05,
                },
                blue: Role {
                    hue: 215.0,
                    sat: 0.14,
                },
                cyan: Role {
                    hue: 192.0,
                    sat: 0.84,
                },
                yellow: Role {
                    hue: 22.0,
                    sat: 0.96,
                },
                red: Role {
                    hue: 4.0,
                    sat: 0.88,
                },
                green: Role {
                    hue: 146.0,
                    sat: 0.72,
                },
                magenta: Role {
                    hue: 286.0,
                    sat: 0.68,
                },
                lum_scale: 0.90,
                lum_add: 0.085,
            },
            // Deep obsidian palette with violet-magenta, coral, and ice-blue accents.
            Theme::MidnightPulse => Spec {
                bg: 0x0F1016,
                neutral: Role {
                    hue: 232.0,
                    sat: 0.10,
                },
                blue: Role {
                    hue: 236.0,
                    sat: 0.44,
                },
                cyan: Role {
                    hue: 194.0,
                    sat: 0.90,
                },
                yellow: Role {
                    hue: 12.0,
                    sat: 0.94,
                },
                red: Role {
                    hue: 350.0,
                    sat: 0.92,
                },
                green: Role {
                    hue: 155.0,
                    sat: 0.78,
                },
                magenta: Role {
                    hue: 272.0,
                    sat: 0.88,
                },
                lum_scale: 0.92,
                lum_add: 0.075,
            },
            // Cool frosted slate-blue palette with soft sage and sand-gold accents.
            Theme::NordicMist => Spec {
                bg: 0x11171C,
                neutral: Role {
                    hue: 204.0,
                    sat: 0.14,
                },
                blue: Role {
                    hue: 204.0,
                    sat: 0.34,
                },
                cyan: Role {
                    hue: 196.0,
                    sat: 0.62,
                },
                yellow: Role {
                    hue: 42.0,
                    sat: 0.72,
                },
                red: Role {
                    hue: 358.0,
                    sat: 0.68,
                },
                green: Role {
                    hue: 140.0,
                    sat: 0.46,
                },
                magenta: Role {
                    hue: 292.0,
                    sat: 0.44,
                },
                lum_scale: 0.90,
                lum_add: 0.095,
            },
        }
    }
}

/// Remap a classic dark-theme 0xRRGGBB color onto the warm Paper Light palette:
/// dark backgrounds become ivory/stone paper, near-white becomes charcoal ink,
/// and chromatic roles shift to deep burnt-orange, drafting blue, brick red,
/// forest green, and plum for crisp contrast on paper.
fn map_paper_light(rgb: u32) -> u32 {
    if rgb == 0 {
        return 0xF4F1EA;
    }
    let r = ((rgb >> 16) & 0xFF) as u8;
    let g = ((rgb >> 8) & 0xFF) as u8;
    let b = (rgb & 0xFF) as u8;
    let (h, s, l) = rgb_to_hsl(r, g, b);

    // Warm ivory/stone surfaces for low-luminance colors and neutrals.
    if s < 0.17 || l < 0.24 {
        let inv_l = (0.955 - l * 0.835).clamp(0.12, 0.96);
        let sat = if inv_l > 0.78 {
            0.22
        } else if inv_l > 0.50 {
            0.10
        } else {
            0.04
        };
        return hsl_to_rgb(40.0, sat, inv_l);
    }

    // Deep high-contrast ink roles on warm paper.
    let (hue, sat, base_l): (f32, f32, f32) = if h < 18.0 || h >= 340.0 {
        (4.0, 0.70, 0.39) // brick red
    } else if h < 72.0 {
        (20.0, 0.80, 0.40) // burnt orange / rust
    } else if h < 170.0 {
        (140.0, 0.50, 0.27) // forest green
    } else if h < 202.0 {
        (200.0, 0.82, 0.29) // drafting teal-blue
    } else if h < 268.0 {
        (205.0, 0.68, 0.32) // slate ink blue
    } else {
        (315.0, 0.42, 0.34) // deep plum
    };

    // Keep dark accent borders/fills slightly softer than bright text ink.
    let out_l = if l < 0.42 {
        (base_l + 0.36).clamp(0.50, 0.86)
    } else {
        (base_l + (1.0 - l) * 0.10).clamp(0.24, 0.44)
    };
    let out_s = (sat * (0.55 + 0.45 * s.clamp(0.0, 1.0))).clamp(0.20, 0.90);
    hsl_to_rgb(hue, out_s, out_l)
}

fn classify(h: f32, s: f32, spec: &Spec) -> Role {
    if s < 0.17 {
        return spec.neutral;
    }
    if h < 18.0 || h >= 340.0 {
        spec.red
    } else if h < 72.0 {
        spec.yellow
    } else if h < 170.0 {
        spec.green
    } else if h < 202.0 {
        spec.cyan
    } else if h < 268.0 {
        spec.blue
    } else {
        spec.magenta
    }
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let r = r as f32 / 255.0;
    let g = g as f32 / 255.0;
    let b = b as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d <= 1e-6 {
        return (0.0, 0.0, l);
    }
    let denom = 1.0 - (2.0 * l - 1.0).abs();
    let s = if denom > 1e-6 { d / denom } else { 0.0 };
    let h = if max == r {
        60.0 * (((g - b) / d) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };
    (h, s.clamp(0.0, 1.0), l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> u32 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match hp as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        5 => (c, 0.0, x),
        _ => (0.0, 0.0, 0.0),
    };
    let m = l - c * 0.5;
    let to_u8 = |v: f32| ((v + m).clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    (to_u8(r1) << 16) | (to_u8(g1) << 8) | to_u8(b1)
}

static LUTS: [OnceLock<Vec<u32>>; ALL_THEMES.len()] = [const { OnceLock::new() }; ALL_THEMES.len()];

fn lut_for(theme: Theme) -> &'static [u32] {
    LUTS[theme.index()].get_or_init(|| {
        let mut lut = Vec::with_capacity(32768);
        for idx in 0..32768u32 {
            let r5 = (idx >> 10) & 31;
            let g5 = (idx >> 5) & 31;
            let b5 = idx & 31;
            let r = (r5 << 3) | (r5 >> 2);
            let g = (g5 << 3) | (g5 >> 2);
            let b = (b5 << 3) | (b5 >> 2);
            lut.push(theme.map_color((r << 16) | (g << 8) | b));
        }
        lut
    })
}

/// Per-user config file holding the last selected theme preset.
pub fn config_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(base).join("loomtrak-studio").join("theme"))
    }
    #[cfg(target_os = "macos")]
    {
        let base = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(base)
                .join("Library")
                .join("Application Support")
                .join("loomtrak-studio")
                .join("theme"),
        )
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("loomtrak-studio").join("theme"))
    }
}

pub fn load_from_path(path: &Path) -> Option<Theme> {
    let text = std::fs::read_to_string(path).ok()?;
    Theme::parse(text.trim())
}

pub fn save_to_path(path: &Path, theme: Theme) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, format!("{}\n", theme.slug()))
}

/// Load the saved preset, if any.
pub fn load_saved() -> Option<Theme> {
    config_path().and_then(|p| load_from_path(&p))
}
