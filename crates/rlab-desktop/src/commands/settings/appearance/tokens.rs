//! Colour presets as the window's design tokens (`--rl-*` in `ui/src/app.css`), and the
//! tokens derived from four custom colours. Graphite and Light are exactly the default
//! dark and light tokens, so an untouched preset looks like the app's own theme.

use rlab_app::appearance::{Palette, Preset};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tokens {
    pub bg: u32,
    pub surface: u32,
    pub surface_2: u32,
    pub surface_3: u32,
    pub line: u32,
    pub line_strong: u32,
    pub text: u32,
    pub muted: u32,
    pub faint: u32,
    pub accent: u32,
    pub accent_fg: u32,
    pub agent: u32,
    pub success: u32,
    pub warning: u32,
    pub danger: u32,
    pub info: u32,
}

const GRAPHITE: Tokens = Tokens {
    bg: 0x0a0c10,
    surface: 0x11141a,
    surface_2: 0x171b23,
    surface_3: 0x1f242e,
    line: 0x252b36,
    line_strong: 0x343c4b,
    text: 0xe8ebf1,
    muted: 0x8f98ab,
    faint: 0x5f687a,
    accent: 0x2dd4bf,
    accent_fg: 0x03201c,
    agent: 0xa78bfa,
    success: 0x34d399,
    warning: 0xfbbf24,
    danger: 0xf87171,
    info: 0x60a5fa,
};

const NORD: Tokens = Tokens {
    bg: 0x2e3440,
    surface: 0x343b48,
    surface_2: 0x3b4252,
    surface_3: 0x434c5e,
    line: 0x434c5e,
    line_strong: 0x4c566a,
    text: 0xeceff4,
    muted: 0xb4bccb,
    faint: 0x7b8698,
    accent: 0x88c0d0,
    accent_fg: 0x1d2530,
    agent: 0xb48ead,
    success: 0xa3be8c,
    warning: 0xebcb8b,
    danger: 0xbf616a,
    info: 0x81a1c1,
};

const LIGHT: Tokens = Tokens {
    bg: 0xf6f7f9,
    surface: 0xffffff,
    surface_2: 0xf1f3f6,
    surface_3: 0xe7eaf0,
    line: 0xe1e5eb,
    line_strong: 0xc9d0da,
    text: 0x111520,
    muted: 0x576073,
    faint: 0x8a93a3,
    accent: 0x0d9488,
    accent_fg: 0xffffff,
    agent: 0x7c3aed,
    success: 0x059669,
    warning: 0xb45309,
    danger: 0xdc2626,
    info: 0x2563eb,
};

const CONTRAST: Tokens = Tokens {
    bg: 0x000000,
    surface: 0x0a0a0a,
    surface_2: 0x151515,
    surface_3: 0x222222,
    line: 0x9a9a9a,
    line_strong: 0xd6d6d6,
    text: 0xffffff,
    muted: 0xf0f0f0,
    faint: 0xc4c4c4,
    accent: 0xffe466,
    accent_fg: 0x000000,
    agent: 0xd4bbff,
    success: 0x5cff9d,
    warning: 0xffd23f,
    danger: 0xff7070,
    info: 0x82c8ff,
};

pub fn base(preset: Preset) -> Tokens {
    match preset {
        Preset::Graphite => GRAPHITE,
        Preset::Nord => NORD,
        Preset::Light => LIGHT,
        Preset::Contrast => CONTRAST,
    }
}

pub fn palette_of(tokens: &Tokens) -> Palette {
    Palette {
        background: tokens.bg,
        surface: tokens.surface,
        text: tokens.text,
        accent: tokens.accent,
    }
}

fn channels(color: u32) -> [f64; 3] {
    [16, 8, 0].map(|shift| f64::from((color >> shift) & 0xff) / 255.0)
}

/// `from` moved `amount` (0 to 1) of the way towards `to`, like CSS `color-mix` in sRGB.
pub fn mix(from: u32, to: u32, amount: f64) -> u32 {
    let [a, b] = [channels(from), channels(to)];
    (0..3).fold(0, |color, index| {
        let value = a[index] + (b[index] - a[index]) * amount;
        let byte = (value * 255.0).round().clamp(0.0, 255.0) as u32;
        (color << 8) | byte
    })
}

/// HSL lightness, 0 to 1.
pub fn lightness(color: u32) -> f64 {
    let [r, g, b] = channels(color);
    (r.max(g).max(b) + r.min(g).min(b)) / 2.0
}

/// The rest of a theme from four colours; status colours stay the preset's own.
pub fn derive(preset: Preset, palette: Palette) -> Tokens {
    let base = base(preset);
    let contrast = preset == Preset::Contrast;
    let Palette {
        background,
        surface,
        text,
        accent,
    } = palette;
    let towards_text = |amount: f64| mix(surface, text, amount);
    Tokens {
        bg: background,
        surface,
        surface_2: towards_text(0.04),
        surface_3: towards_text(0.08),
        line: towards_text(if contrast { 0.6 } else { 0.12 }),
        line_strong: towards_text(if contrast { 0.85 } else { 0.2 }),
        text,
        muted: if contrast {
            text
        } else {
            mix(background, text, 0.62)
        },
        faint: mix(background, text, if contrast { 0.78 } else { 0.42 }),
        accent,
        accent_fg: if lightness(accent) > 0.55 {
            mix(accent, 0x000000, 0.88)
        } else {
            0xffffff
        },
        ..base
    }
}

/// The tokens for a preset and its custom colours, if any.
pub fn tokens(preset: Preset, custom: Option<Palette>) -> Tokens {
    custom.map_or_else(|| base(preset), |palette| derive(preset, palette))
}

pub fn is_light(tokens: &Tokens) -> bool {
    lightness(tokens.bg) > 0.5
}

impl Tokens {
    /// Each token as its CSS variable name and `#RRGGBB` value.
    pub fn css(&self) -> Vec<(&'static str, String)> {
        let hex = rlab_app::appearance::format_hex;
        vec![
            ("--rl-bg", hex(self.bg)),
            ("--rl-surface", hex(self.surface)),
            ("--rl-surface-2", hex(self.surface_2)),
            ("--rl-surface-3", hex(self.surface_3)),
            ("--rl-line", hex(self.line)),
            ("--rl-line-strong", hex(self.line_strong)),
            ("--rl-text", hex(self.text)),
            ("--rl-muted", hex(self.muted)),
            ("--rl-faint", hex(self.faint)),
            ("--rl-accent", hex(self.accent)),
            ("--rl-accent-fg", hex(self.accent_fg)),
            ("--rl-agent", hex(self.agent)),
            ("--rl-success", hex(self.success)),
            ("--rl-warning", hex(self.warning)),
            ("--rl-danger", hex(self.danger)),
            ("--rl-info", hex(self.info)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untouched_presets_are_their_own_tokens() {
        assert_eq!(tokens(Preset::Graphite, None), GRAPHITE);
        assert!(!is_light(&tokens(Preset::Graphite, None)));
        assert!(is_light(&tokens(Preset::Light, None)));
        assert!(!is_light(&tokens(Preset::Contrast, None)));
    }

    #[test]
    fn mixing_moves_towards_the_second_colour() {
        assert_eq!(mix(0x000000, 0xffffff, 0.0), 0x000000);
        assert_eq!(mix(0x000000, 0xffffff, 1.0), 0xffffff);
        assert_eq!(mix(0x000000, 0xffffff, 0.5), 0x808080);
        assert_eq!(mix(0x102030, 0x102030, 0.3), 0x102030);
    }

    #[test]
    fn custom_colours_derive_the_surfaces_lines_and_text() {
        let palette = Palette {
            background: 0x101010,
            surface: 0x202020,
            text: 0xf0f0f0,
            accent: 0x3060c0,
        };
        let derived = derive(Preset::Graphite, palette);
        assert_eq!(derived.bg, 0x101010);
        assert_eq!(derived.surface_2, mix(0x202020, 0xf0f0f0, 0.04));
        assert!(lightness(derived.line) > lightness(derived.surface_3));
        assert!(lightness(derived.muted) > lightness(derived.faint));
        assert_eq!(derived.accent_fg, 0xffffff);
        assert_eq!(derived.danger, GRAPHITE.danger);
    }

    #[test]
    fn a_light_accent_gets_dark_text_on_it() {
        let palette = palette_of(&CONTRAST);
        let derived = derive(Preset::Contrast, palette);
        assert!(lightness(derived.accent_fg) < 0.2);
        assert_eq!(derived.muted, derived.text);
    }

    #[test]
    fn a_light_custom_background_makes_a_light_theme() {
        let mut palette = palette_of(&GRAPHITE);
        palette.background = 0xfafafa;
        assert!(is_light(&derive(Preset::Graphite, palette)));
    }

    #[test]
    fn css_names_match_the_app_tokens() {
        let css = GRAPHITE.css();
        assert_eq!(css.len(), 16);
        assert_eq!(css[0], ("--rl-bg", "#0A0C10".to_string()));
    }
}
