//! Personal display preferences for the studio.
use std::{collections::BTreeMap, fs, io, path::PathBuf};

use super::Studio;
use gpui_kit::{
    component::{
        button::*,
        input::{Input, InputState},
        *,
    },
    *,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
enum Preset {
    #[default]
    Graphite,
    Nord,
    Light,
    Contrast,
}

impl Preset {
    fn name(self) -> &'static str {
        match self {
            Self::Graphite => "Graphite",
            Self::Nord => "Nord",
            Self::Light => "Light",
            Self::Contrast => "High contrast",
        }
    }

    fn palette(self) -> Palette {
        let (background, surface, text, accent) = match self {
            Self::Graphite => (0x191a1d, 0x24262a, 0xededee, 0x97d7c5),
            Self::Nord => (0x2e3440, 0x3b4252, 0xeceff4, 0x88c0d0),
            Self::Light => (0xf8fafc, 0xffffff, 0x192733, 0x135e76),
            Self::Contrast => (0x000000, 0x121212, 0xffffff, 0xffe466),
        };
        Palette {
            background,
            surface,
            text,
            accent,
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
struct Palette {
    background: u32,
    surface: u32,
    text: u32,
    accent: u32,
}

#[derive(Deserialize, Serialize)]
#[serde(default)]
struct Preferences {
    preset: Preset,
    palettes: BTreeMap<Preset, Palette>,
    font: i32,
    zoom: i32,
    density: i32,
    radius: i32,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            preset: Preset::Graphite,
            palettes: Default::default(),
            font: 16,
            zoom: 100,
            density: 12,
            radius: 8,
        }
    }
}

impl Preferences {
    fn path() -> io::Result<PathBuf> {
        rlab_core::project::settings::prefs_path()
            .map(|path| path.with_file_name("appearance.json"))
            .ok_or_else(|| io::Error::other("Missing settings directory"))
    }

    fn load() -> io::Result<Self> {
        let path = Self::path()?;
        match fs::File::open(path) {
            Ok(file) => Ok(serde_json::from_reader(file)?),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(err),
        }
    }

    fn save(&self) -> io::Result<()> {
        let path = Self::path()?;
        fs::create_dir_all(path.parent().expect("settings directory"))?;
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(temp, path)
    }

    fn palette(&self) -> Palette {
        self.palettes
            .get(&self.preset)
            .copied()
            .unwrap_or_else(|| self.preset.palette())
    }
}

pub struct Appearance {
    prefs: Preferences,
    colors: [Entity<InputState>; 4],
    error: Option<String>,
}

impl Appearance {
    pub fn load(window: &mut Window, cx: &mut Context<Studio>) -> Self {
        let (prefs, error) = match Preferences::load() {
            Ok(prefs) => (prefs, None),
            Err(err) => (Preferences::default(), Some(err.to_string())),
        };
        let colors = std::array::from_fn(|_| cx.new(|cx| InputState::new(window, cx)));
        let mut appearance = Self {
            prefs,
            colors,
            error,
        };
        appearance.sync_inputs(window, cx);
        appearance.apply(cx);
        appearance
    }

    fn sync_inputs(&mut self, window: &mut Window, cx: &mut App) {
        let p = self.prefs.palette();
        for (input, color) in self
            .colors
            .iter()
            .zip([p.background, p.surface, p.text, p.accent])
        {
            input.update(cx, |state, cx| {
                state.set_value(format!("#{color:06X}"), window, cx)
            });
        }
    }

    pub fn padding(&self) -> Pixels {
        px(self.prefs.density.clamp(4, 24) as f32 * self.scale())
    }

    pub fn font(&self) -> Pixels {
        px(self.prefs.font.clamp(12, 24) as f32 * self.scale())
    }

    fn scale(&self) -> f32 {
        self.prefs.zoom.clamp(75, 150) as f32 / 100.0
    }

    pub fn layout(&self, window: &mut Window) {
        window.set_rem_size(self.font());
    }

    fn apply(&self, cx: &mut App) {
        let mode = if self.prefs.preset == Preset::Light {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        Theme::change(mode, None, cx);
        let palette = self.prefs.palette();
        let text: Hsla = rgb(palette.text).into();
        let surface: Hsla = rgb(palette.surface).into();
        let accent: Hsla = rgb(palette.accent).into();
        let button_hover = surface.blend(accent.opacity(0.55));
        let button_active = surface.blend(accent.opacity(0.72));
        let contrast = self.prefs.preset == Preset::Contrast;
        Theme::update(cx, |t| {
            t.background = rgb(palette.background).into();
            t.foreground = text;
            t.sidebar = surface;
            t.sidebar_foreground = text;
            t.muted = surface;
            t.muted_foreground = if contrast {
                text
            } else {
                surface.blend(text.opacity(0.72))
            };
            t.border = surface.blend(text.opacity(if contrast { 0.85 } else { 0.21 }));
            t.sidebar_border = t.border;
            t.primary = accent;
            t.primary_foreground = if accent.l > 0.55 {
                Hsla::black()
            } else {
                Hsla::white()
            };
            t.button_hover = button_hover;
            t.button_active = button_active;
            t.button_secondary_hover = button_hover;
            t.button_secondary_active = button_active;
            t.button_primary = accent;
            t.button_primary_foreground = t.primary_foreground;
            t.button_primary_hover = accent.blend(text.opacity(0.26));
            t.button_primary_active = accent.blend(text.opacity(0.4));
            t.accent = surface.blend(accent.opacity(0.22));
            t.accent_foreground = text;
            t.ring = accent;
            t.font_size = self.font();
            t.radius = px(self.prefs.radius.clamp(0, 18) as f32 * self.scale());
            t.radius_lg = t.radius * 1.5;
        });
    }

    fn save(&mut self, cx: &mut Context<Studio>) {
        self.error = self
            .prefs
            .save()
            .err()
            .map(|err| format!("Could not save appearance: {err}"));
        self.apply(cx);
        cx.notify();
    }

    pub fn adjust_font(&mut self, delta: i32, cx: &mut Context<Studio>) {
        self.prefs.font = self.prefs.font.saturating_add(delta).clamp(12, 24);
        self.save(cx);
    }

    pub fn reset_font(&mut self, cx: &mut Context<Studio>) {
        self.prefs.font = 16;
        self.save(cx);
    }

    fn apply_colors(&mut self, cx: &mut Context<Studio>) {
        let mut values = [0; 4];
        for (input, color) in self.colors.iter().zip(&mut values) {
            let value = input.read(cx).value();
            let hex = value.trim().trim_start_matches('#');
            let Ok(parsed) = u32::from_str_radix(hex, 16) else {
                self.error = Some("Enter six hexadecimal digits for each colour.".into());
                cx.notify();
                return;
            };
            if hex.len() != 6 {
                self.error = Some("Enter six hexadecimal digits for each colour.".into());
                cx.notify();
                return;
            }
            *color = parsed;
        }
        let [background, surface, text, accent] = values;
        self.prefs.palettes.insert(
            self.prefs.preset,
            Palette {
                background,
                surface,
                text,
                accent,
            },
        );
        self.save(cx);
    }
}

impl Studio {
    pub fn appearance_panel(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let appearance = &self.appearance;
        let prefs = &appearance.prefs;
        let mut presets = div().h_flex().gap_2().flex_wrap();
        for preset in [
            Preset::Graphite,
            Preset::Nord,
            Preset::Light,
            Preset::Contrast,
        ] {
            let button = Button::new(preset.name()).label(preset.name());
            let button = if preset == prefs.preset {
                button.primary()
            } else {
                button
            };
            presets = presets.child(button.on_click(cx.listener(move |studio, _, window, cx| {
                studio.appearance.prefs.preset = preset;
                studio.appearance.sync_inputs(window, cx);
                studio.appearance.save(cx);
            })));
        }
        let mut panel = div()
            .id("appearance-form")
            .v_flex()
            .gap_3()
            .p(appearance.padding())
            .overflow_y_scroll()
            .size_full()
            .child(div().text_xl().child("Appearance"))
            .child(presets);
        panel = panel.child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("Font shortcuts: Ctrl+= / Ctrl+- · Ctrl+0 resets"),
        );
        for (label, input) in ["Background", "Panel", "Text", "Accent"]
            .into_iter()
            .zip(&appearance.colors)
        {
            panel = panel.child(
                div()
                    .h_flex()
                    .gap_3()
                    .child(div().w(px(115.)).child(label))
                    .child(div().w(px(150.)).child(Input::new(input))),
            );
        }
        panel = panel.child(
            div().h_flex().child(
                Button::new("apply-colours")
                    .label("Apply colours")
                    .on_click(cx.listener(|studio, _, _, cx| studio.appearance.apply_colors(cx))),
            ),
        );
        for (i, (label, current, min, max, step, suffix)) in [
            ("Font size", prefs.font, 12, 24, 1, " px"),
            ("UI scale", prefs.zoom, 75, 150, 5, "%"),
            ("Spacing", prefs.density, 4, 24, 2, " px"),
            ("Corner radius", prefs.radius, 0, 18, 1, " px"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut row = div().h_flex().gap_2().child(div().w(px(115.)).child(label));
            for (sign, text) in [(-1, "−"), (1, "+")] {
                if sign == 1 {
                    row = row.child(
                        div()
                            .w(px(60.))
                            .text_center()
                            .child(format!("{current}{suffix}")),
                    );
                }
                row = row.child(
                    Button::new(SharedString::from(format!("adjust-{i}-{sign}")))
                        .label(text)
                        .disabled(if sign < 0 {
                            current <= min
                        } else {
                            current >= max
                        })
                        .on_click(cx.listener(move |studio, _, _, cx| {
                            let prefs = &mut studio.appearance.prefs;
                            let setting = match i {
                                0 => &mut prefs.font,
                                1 => &mut prefs.zoom,
                                2 => &mut prefs.density,
                                _ => &mut prefs.radius,
                            };
                            *setting = setting.saturating_add(sign * step).clamp(min, max);
                            studio.appearance.save(cx);
                        })),
                );
            }
            panel = panel.child(row);
        }
        if let Some(error) = &appearance.error {
            panel = panel.child(error.clone());
        }
        panel
    }
}
