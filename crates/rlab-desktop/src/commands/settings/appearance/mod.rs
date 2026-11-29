//! Appearance (§24): the colour preset, custom colours, text size, UI scale, spacing and
//! corner radius, saved in the `appearance.json` the GPUI studio also reads. The screen
//! applies what [`AppearanceView`] says (CSS variables); the window zoom is set here.

mod tokens;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rlab_app::appearance::{self, Palette, Preferences, Preset, Setting};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum PresetId {
    Graphite,
    Nord,
    Light,
    Contrast,
}

impl From<Preset> for PresetId {
    fn from(preset: Preset) -> Self {
        match preset {
            Preset::Graphite => PresetId::Graphite,
            Preset::Nord => PresetId::Nord,
            Preset::Light => PresetId::Light,
            Preset::Contrast => PresetId::Contrast,
        }
    }
}

impl From<PresetId> for Preset {
    fn from(preset: PresetId) -> Self {
        match preset {
            PresetId::Graphite => Preset::Graphite,
            PresetId::Nord => Preset::Nord,
            PresetId::Light => Preset::Light,
            PresetId::Contrast => Preset::Contrast,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum AppearanceSetting {
    TextSize,
    Scale,
    Spacing,
    Radius,
}

impl From<AppearanceSetting> for Setting {
    fn from(setting: AppearanceSetting) -> Self {
        match setting {
            AppearanceSetting::TextSize => Setting::Font,
            AppearanceSetting::Scale => Setting::Zoom,
            AppearanceSetting::Spacing => Setting::Density,
            AppearanceSetting::Radius => Setting::Radius,
        }
    }
}

impl From<Setting> for AppearanceSetting {
    fn from(setting: Setting) -> Self {
        match setting {
            Setting::Font => AppearanceSetting::TextSize,
            Setting::Zoom => AppearanceSetting::Scale,
            Setting::Density => AppearanceSetting::Spacing,
            Setting::Radius => AppearanceSetting::Radius,
        }
    }
}

/// Four colours as `#RRGGBB`, the way the researcher edits them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ColorSet {
    pub background: String,
    pub surface: String,
    pub text: String,
    pub accent: String,
}

impl From<Palette> for ColorSet {
    fn from(palette: Palette) -> Self {
        let hex = appearance::format_hex;
        ColorSet {
            background: hex(palette.background),
            surface: hex(palette.surface),
            text: hex(palette.text),
            accent: hex(palette.accent),
        }
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PresetView {
    pub id: PresetId,
    pub name: String,
    pub light: bool,
    /// The colours it shows now, custom ones included.
    pub swatch: ColorSet,
    pub custom: bool,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceSettingView {
    pub id: AppearanceSetting,
    pub label: String,
    pub hint: String,
    pub value: i32,
    pub min: i32,
    pub max: i32,
    pub default: i32,
    /// "16 px", "110%".
    pub display: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CssVar {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceView {
    pub preset: PresetId,
    pub presets: Vec<PresetView>,
    pub colors: ColorSet,
    /// Whether the current preset's colours are custom.
    pub custom: bool,
    pub light: bool,
    pub settings: Vec<AppearanceSettingView>,
    /// CSS variables to set on the document.
    pub vars: Vec<CssVar>,
    /// Window zoom from the text size and UI scale; 1 is 100%.
    pub zoom: f64,
    /// Whether the researcher has saved preferences yet.
    pub saved: bool,
    pub problem: Option<String>,
}

fn setting_view(prefs: &Preferences, setting: Setting) -> AppearanceSettingView {
    let bounds = setting.bounds();
    let value = prefs.get(setting);
    let (label, hint, display) = match setting {
        Setting::Font => (
            "Text size",
            "Ctrl+= larger, Ctrl+- smaller, Ctrl+0 resets.",
            format!("{value} px"),
        ),
        Setting::Zoom => ("UI scale", "Zooms the whole window.", format!("{value}%")),
        Setting::Density => (
            "Spacing",
            "Room inside and between controls.",
            format!("{value} px"),
        ),
        Setting::Radius => (
            "Corner radius",
            "How round panels and buttons are.",
            format!("{value} px"),
        ),
    };
    AppearanceSettingView {
        id: setting.into(),
        label: label.into(),
        hint: hint.into(),
        value,
        min: bounds.min,
        max: bounds.max,
        default: bounds.default,
        display,
    }
}

fn var(name: &str, value: String) -> CssVar {
    CssVar {
        name: name.into(),
        value,
    }
}

/// Spacing and radius as the Tailwind variables the screens are built from. Spacing
/// moves gently (12 px is 1×), so the smallest and largest settings stay usable.
fn layout_vars(prefs: &Preferences) -> Vec<CssVar> {
    let spacing = 1.0 + f64::from(prefs.get(Setting::Density) - 12) / 48.0;
    let radius = f64::from(prefs.get(Setting::Radius)) / 8.0;
    let mut vars = vec![var("--spacing", format!("{:.4}rem", 0.25 * spacing))];
    for (name, rem) in [
        ("--radius-sm", 0.25),
        ("--radius-md", 0.375),
        ("--radius-lg", 0.5),
        ("--radius-xl", 0.75),
        ("--radius-2xl", 1.0),
    ] {
        vars.push(var(name, format!("{:.4}rem", rem * radius)));
    }
    vars.push(var("--rl-radius-panel", format!("{:.2}px", 12.0 * radius)));
    vars
}

pub fn appearance_view(
    prefs: &Preferences,
    saved: bool,
    problem: Option<String>,
) -> AppearanceView {
    let current = tokens::tokens(prefs.preset, prefs.custom_palette());
    let presets = Preset::ALL
        .into_iter()
        .map(|preset| {
            let custom = prefs.palettes.get(&preset).copied();
            let shown = tokens::tokens(preset, custom);
            PresetView {
                id: preset.into(),
                name: preset.name().into(),
                light: tokens::is_light(&shown),
                swatch: tokens::palette_of(&shown).into(),
                custom: custom.is_some(),
            }
        })
        .collect();
    let mut vars: Vec<CssVar> = current
        .css()
        .into_iter()
        .map(|(name, value)| var(name, value))
        .collect();
    vars.extend(layout_vars(prefs));
    let zoom =
        f64::from(prefs.get(Setting::Font)) / 16.0 * f64::from(prefs.get(Setting::Zoom)) / 100.0;
    AppearanceView {
        preset: prefs.preset.into(),
        presets,
        colors: tokens::palette_of(&current).into(),
        custom: prefs.custom_palette().is_some(),
        light: tokens::is_light(&current),
        settings: Setting::ALL
            .into_iter()
            .map(|setting| setting_view(prefs, setting))
            .collect(),
        vars,
        zoom,
        saved,
        problem,
    }
}

pub fn check_color(text: &str) -> Option<String> {
    appearance::parse_hex(text)
        .is_none()
        .then(|| "Enter six hexadecimal digits, like #2DD4BF.".to_string())
}

/// Set the current preset's colours; the preset's own colours clear the custom ones.
pub fn set_colors(prefs: &mut Preferences, colors: &ColorSet) -> Result<(), String> {
    let parse = |text: &str| {
        appearance::parse_hex(text)
            .ok_or_else(|| "Enter six hexadecimal digits for each colour.".to_string())
    };
    let palette = Palette {
        background: parse(&colors.background)?,
        surface: parse(&colors.surface)?,
        text: parse(&colors.text)?,
        accent: parse(&colors.accent)?,
    };
    if palette == tokens::palette_of(&tokens::base(prefs.preset)) {
        prefs.clear_custom_palette();
    } else {
        prefs.set_custom_palette(palette);
    }
    Ok(())
}

/// Switch between a light and a dark preset when the window's theme switch is used.
pub fn follow_theme(prefs: &mut Preferences, light: bool) -> bool {
    let current = tokens::tokens(prefs.preset, prefs.custom_palette());
    if tokens::is_light(&current) == light {
        return false;
    }
    prefs.preset = if light {
        Preset::Light
    } else {
        Preset::Graphite
    };
    true
}

/// Saves of the one file are serialised, so quick changes (holding Ctrl+=) are not lost.
static FILE: Mutex<()> = Mutex::new(());

/// The preferences on disk, whether there are any, and why they could not be read.
fn load(path: Option<&Path>) -> (Preferences, bool, Option<String>) {
    let Some(path) = path else {
        let problem = "HOME is not set, so appearance cannot be saved.".to_string();
        return (Preferences::default(), false, Some(problem));
    };
    match Preferences::load(path) {
        Ok(Some(prefs)) => (prefs, true, None),
        Ok(None) => (Preferences::default(), false, None),
        Err(err) => {
            let problem = format!("Could not read your appearance settings: {err}");
            (Preferences::default(), false, Some(problem))
        }
    }
}

/// Load, change and save the preferences. A failed save still shows the change (as the
/// studio did) and says it was not saved.
pub fn change(
    path: Option<&Path>,
    edit: impl FnOnce(&mut Preferences) -> Result<bool, String>,
) -> Result<AppearanceView, String> {
    let _guard = FILE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (mut prefs, mut saved, mut problem) = load(path);
    if !edit(&mut prefs)? {
        return Ok(appearance_view(&prefs, saved, problem));
    }
    if let Some(path) = path {
        match prefs.save(path) {
            Ok(()) => {
                saved = true;
                problem = None;
            }
            Err(err) => problem = Some(format!("Could not save appearance: {err}")),
        }
    }
    Ok(appearance_view(&prefs, saved, problem))
}

fn file() -> Option<PathBuf> {
    appearance::path()
}

async fn run(
    webview: tauri::Webview,
    edit: impl FnOnce(&mut Preferences) -> Result<bool, String> + Send + 'static,
) -> Result<AppearanceView, String> {
    let mut view = super::blocking(move || change(file().as_deref(), edit)).await?;
    if let Err(err) = webview.set_zoom(view.zoom) {
        view.problem = Some(format!("Could not change the window zoom: {err}"));
    }
    Ok(view)
}

#[tauri::command]
#[specta::specta]
pub async fn appearance_load(webview: tauri::Webview) -> Result<AppearanceView, String> {
    run(webview, |_| Ok(false)).await
}

#[tauri::command]
#[specta::specta]
pub async fn appearance_set_preset(
    webview: tauri::Webview,
    preset: PresetId,
) -> Result<AppearanceView, String> {
    run(webview, move |prefs| {
        prefs.preset = preset.into();
        Ok(true)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn appearance_check_color(text: String) -> Result<Option<String>, String> {
    Ok(check_color(&text))
}

#[tauri::command]
#[specta::specta]
pub async fn appearance_set_colors(
    webview: tauri::Webview,
    colors: ColorSet,
) -> Result<AppearanceView, String> {
    run(webview, move |prefs| {
        set_colors(prefs, &colors).map(|()| true)
    })
    .await
}

/// Go back to the current preset's own colours.
#[tauri::command]
#[specta::specta]
pub async fn appearance_reset_colors(webview: tauri::Webview) -> Result<AppearanceView, String> {
    run(webview, |prefs| {
        prefs.clear_custom_palette();
        Ok(true)
    })
    .await
}

/// Move a setting `steps` steps up, or down when negative.
#[tauri::command]
#[specta::specta]
pub async fn appearance_adjust(
    webview: tauri::Webview,
    setting: AppearanceSetting,
    steps: i32,
) -> Result<AppearanceView, String> {
    run(webview, move |prefs| {
        prefs.adjust(setting.into(), steps);
        Ok(true)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn appearance_reset(
    webview: tauri::Webview,
    setting: AppearanceSetting,
) -> Result<AppearanceView, String> {
    run(webview, move |prefs| {
        prefs.reset(setting.into());
        Ok(true)
    })
    .await
}

/// The window's light/dark switch was used: pick a preset of that kind if needed.
#[tauri::command]
#[specta::specta]
pub async fn appearance_follow_theme(
    webview: tauri::Webview,
    light: bool,
) -> Result<AppearanceView, String> {
    run(webview, move |prefs| Ok(follow_theme(prefs, light))).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rlab/appearance.json");
        (dir, path)
    }

    #[test]
    fn nothing_saved_shows_graphite_at_100_percent() {
        let (_dir, path) = temp_file();
        let view = change(Some(&path), |_| Ok(false)).unwrap();
        assert_eq!(view.preset, PresetId::Graphite);
        assert!(!view.saved);
        assert!(!view.light);
        assert_eq!(view.zoom, 1.0);
        assert_eq!(view.colors.background, "#0A0C10");
        assert!(!path.exists());
    }

    #[test]
    fn a_change_is_saved_and_read_back() {
        let (_dir, path) = temp_file();
        change(Some(&path), |prefs| {
            prefs.preset = Preset::Light;
            prefs.adjust(Setting::Font, 2);
            Ok(true)
        })
        .unwrap();
        let view = change(Some(&path), |_| Ok(false)).unwrap();
        assert!(view.saved);
        assert_eq!(view.preset, PresetId::Light);
        assert!(view.light);
        assert_eq!(view.settings[0].display, "18 px");
        assert_eq!(view.zoom, 18.0 / 16.0);
    }

    #[test]
    fn a_broken_file_is_reported_and_replaced_on_the_next_change() {
        let (_dir, path) = temp_file();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{").unwrap();
        let view = change(Some(&path), |_| Ok(false)).unwrap();
        assert!(view.problem.unwrap().starts_with("Could not read"));
        let view = change(Some(&path), |prefs| {
            prefs.preset = Preset::Nord;
            Ok(true)
        })
        .unwrap();
        assert_eq!(view.problem, None);
        assert_eq!(view.preset, PresetId::Nord);
    }

    #[test]
    fn invalid_colours_change_nothing() {
        let mut prefs = Preferences::default();
        let mut colors = appearance_view(&prefs, false, None).colors;
        colors.accent = "#12".into();
        let error = set_colors(&mut prefs, &colors).unwrap_err();
        assert_eq!(error, "Enter six hexadecimal digits for each colour.");
        assert_eq!(prefs.custom_palette(), None);
        assert!(check_color("#12").is_some());
        assert_eq!(check_color("#123456"), None);
    }

    #[test]
    fn custom_colours_apply_and_the_presets_own_colours_clear_them() {
        let mut prefs = Preferences::default();
        let original = appearance_view(&prefs, false, None).colors;
        let mut colors = original.clone();
        colors.accent = "#FF8800".into();
        set_colors(&mut prefs, &colors).unwrap();
        let view = appearance_view(&prefs, true, None);
        assert!(view.custom);
        assert!(view.presets[0].custom);
        assert!(view.vars.contains(&var("--rl-accent", "#FF8800".into())));
        set_colors(&mut prefs, &original).unwrap();
        assert_eq!(prefs.custom_palette(), None);
    }

    #[test]
    fn the_theme_switch_picks_a_preset_of_the_other_kind() {
        let mut prefs = Preferences::default();
        assert!(!follow_theme(&mut prefs, false));
        assert!(follow_theme(&mut prefs, true));
        assert_eq!(prefs.preset, Preset::Light);
        assert!(follow_theme(&mut prefs, false));
        assert_eq!(prefs.preset, Preset::Graphite);
    }

    #[test]
    fn spacing_and_radius_become_tailwind_variables() {
        let mut prefs = Preferences::default();
        let vars = layout_vars(&prefs);
        assert_eq!(vars[0], var("--spacing", "0.2500rem".into()));
        assert!(vars.contains(&var("--radius-lg", "0.5000rem".into())));
        prefs.set(Setting::Radius, 0);
        assert!(layout_vars(&prefs).contains(&var("--rl-radius-panel", "0.00px".into())));
    }
}
