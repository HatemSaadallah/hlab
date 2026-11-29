//! The researcher's display preferences, shared by every Assay window, in
//! `~/.config/rlab/appearance.json`: a colour preset with optional custom colours per
//! preset, and text size, UI scale, spacing and corner radius. The file layout is the
//! one the GPUI studio writes, so both apps read each other's choices.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
pub enum Preset {
    #[default]
    Graphite,
    Nord,
    Light,
    Contrast,
}

impl Preset {
    pub const ALL: [Preset; 4] = [
        Preset::Graphite,
        Preset::Nord,
        Preset::Light,
        Preset::Contrast,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Preset::Graphite => "Graphite",
            Preset::Nord => "Nord",
            Preset::Light => "Light",
            Preset::Contrast => "High contrast",
        }
    }

    pub fn is_light(self) -> bool {
        self == Preset::Light
    }
}

/// Four colours, each `0xRRGGBB`, that the rest of a theme is derived from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct Palette {
    pub background: u32,
    pub surface: u32,
    pub text: u32,
    pub accent: u32,
}

/// A numeric preference with its bounds, step and default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    /// Text size in px at 100% scale.
    Font,
    /// UI scale in percent.
    Zoom,
    /// Spacing in px.
    Density,
    /// Corner radius in px.
    Radius,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub min: i32,
    pub max: i32,
    pub step: i32,
    pub default: i32,
}

impl Setting {
    pub const ALL: [Setting; 4] = [
        Setting::Font,
        Setting::Zoom,
        Setting::Density,
        Setting::Radius,
    ];

    pub fn bounds(self) -> Bounds {
        let (min, max, step, default) = match self {
            Setting::Font => (12, 24, 1, 16),
            Setting::Zoom => (75, 150, 5, 100),
            Setting::Density => (4, 24, 2, 12),
            Setting::Radius => (0, 18, 1, 8),
        };
        Bounds {
            min,
            max,
            step,
            default,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Preferences {
    pub preset: Preset,
    /// Custom colours, per preset; a preset without an entry uses its own colours.
    pub palettes: BTreeMap<Preset, Palette>,
    pub font: i32,
    pub zoom: i32,
    pub density: i32,
    pub radius: i32,
}

impl Default for Preferences {
    fn default() -> Self {
        Preferences {
            preset: Preset::Graphite,
            palettes: BTreeMap::new(),
            font: Setting::Font.bounds().default,
            zoom: Setting::Zoom.bounds().default,
            density: Setting::Density.bounds().default,
            radius: Setting::Radius.bounds().default,
        }
    }
}

/// Where the preferences live, next to the personal agent settings.
pub fn path() -> Option<PathBuf> {
    rlab_core::project::settings::prefs_path().map(|path| path.with_file_name("appearance.json"))
}

impl Preferences {
    /// The preferences in `path`, or `None` when nothing has been saved yet.
    pub fn load(path: &Path) -> io::Result<Option<Preferences>> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(err),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(self)?;
        rlab_core::util::fs::write_atomic(path, bytes).map_err(io::Error::other)
    }

    /// The setting's value, within its bounds: a hand-edited file may hold anything.
    pub fn get(&self, setting: Setting) -> i32 {
        let bounds = setting.bounds();
        let value = match setting {
            Setting::Font => self.font,
            Setting::Zoom => self.zoom,
            Setting::Density => self.density,
            Setting::Radius => self.radius,
        };
        value.clamp(bounds.min, bounds.max)
    }

    pub fn set(&mut self, setting: Setting, value: i32) {
        let bounds = setting.bounds();
        let value = value.clamp(bounds.min, bounds.max);
        match setting {
            Setting::Font => self.font = value,
            Setting::Zoom => self.zoom = value,
            Setting::Density => self.density = value,
            Setting::Radius => self.radius = value,
        }
    }

    /// Move the setting `steps` steps up (or down when negative), staying in bounds.
    pub fn adjust(&mut self, setting: Setting, steps: i32) {
        let step = setting.bounds().step;
        let value = self.get(setting).saturating_add(steps.saturating_mul(step));
        self.set(setting, value);
    }

    pub fn reset(&mut self, setting: Setting) {
        self.set(setting, setting.bounds().default);
    }

    /// The current preset's custom colours, if the researcher set any.
    pub fn custom_palette(&self) -> Option<Palette> {
        self.palettes.get(&self.preset).copied()
    }

    pub fn set_custom_palette(&mut self, palette: Palette) {
        self.palettes.insert(self.preset, palette);
    }

    pub fn clear_custom_palette(&mut self) {
        self.palettes.remove(&self.preset);
    }
}

/// `#RRGGBB` (the `#` optional, any case) as `0xRRGGBB`.
pub fn parse_hex(text: &str) -> Option<u32> {
    let hex = text.trim().trim_start_matches('#');
    let six_digits = hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit());
    six_digits
        .then(|| u32::from_str_radix(hex, 16).ok())
        .flatten()
}

pub fn format_hex(color: u32) -> String {
    format!("#{:06X}", color & 0xFF_FFFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_file_the_gpui_studio_writes() {
        let text = r#"{"preset":"Nord","palettes":{"Nord":{"background":3028032,"surface":3883602,"text":15528948,"accent":8962256}},"font":18,"zoom":110,"density":12,"radius":8}"#;
        let prefs: Preferences = serde_json::from_str(text).unwrap();
        assert_eq!(prefs.preset, Preset::Nord);
        assert_eq!(prefs.custom_palette().unwrap().background, 0x2e3440);
        assert_eq!(prefs.get(Setting::Font), 18);
        let written = serde_json::to_string(&prefs).unwrap();
        assert_eq!(written, text);
    }

    #[test]
    fn missing_fields_take_their_defaults() {
        let prefs: Preferences = serde_json::from_str(r#"{"preset":"Light"}"#).unwrap();
        assert_eq!(prefs.preset, Preset::Light);
        assert_eq!(prefs.get(Setting::Font), 16);
        assert_eq!(prefs.get(Setting::Radius), 8);
    }

    #[test]
    fn a_missing_file_is_none_and_a_saved_one_loads_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rlab/appearance.json");
        assert_eq!(Preferences::load(&path).unwrap(), None);
        let mut prefs = Preferences::default();
        prefs.adjust(Setting::Zoom, 2);
        prefs.save(&path).unwrap();
        assert_eq!(Preferences::load(&path).unwrap(), Some(prefs));
    }

    #[test]
    fn a_broken_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("appearance.json");
        std::fs::write(&path, "{ not json").unwrap();
        assert!(Preferences::load(&path).is_err());
    }

    #[test]
    fn adjusting_moves_by_the_step_and_stays_in_bounds() {
        let mut prefs = Preferences::default();
        prefs.adjust(Setting::Density, 1);
        assert_eq!(prefs.density, 14);
        prefs.adjust(Setting::Font, 100);
        assert_eq!(prefs.font, 24);
        prefs.adjust(Setting::Radius, -100);
        assert_eq!(prefs.radius, 0);
        prefs.reset(Setting::Font);
        assert_eq!(prefs.font, 16);
    }

    #[test]
    fn out_of_range_values_in_the_file_read_clamped() {
        let prefs: Preferences = serde_json::from_str(r#"{"zoom":400}"#).unwrap();
        assert_eq!(prefs.get(Setting::Zoom), 150);
    }

    #[test]
    fn custom_colours_belong_to_the_current_preset() {
        let mut prefs = Preferences::default();
        let palette = Palette {
            background: 0,
            surface: 1,
            text: 2,
            accent: 3,
        };
        prefs.set_custom_palette(palette);
        prefs.preset = Preset::Nord;
        assert_eq!(prefs.custom_palette(), None);
        prefs.preset = Preset::Graphite;
        assert_eq!(prefs.custom_palette(), Some(palette));
        prefs.clear_custom_palette();
        assert_eq!(prefs.custom_palette(), None);
    }

    #[test]
    fn hex_colours_need_six_digits() {
        assert_eq!(parse_hex("#97d7c5"), Some(0x97d7c5));
        assert_eq!(parse_hex(" 97D7C5 "), Some(0x97d7c5));
        assert_eq!(parse_hex("#fff"), None);
        assert_eq!(parse_hex("#+12345"), None);
        assert_eq!(parse_hex("#gggggg"), None);
        assert_eq!(format_hex(0x0a0c10), "#0A0C10");
    }
}
