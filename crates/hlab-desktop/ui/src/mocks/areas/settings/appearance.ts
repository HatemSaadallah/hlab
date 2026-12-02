// Fake appearance commands: the four presets' tokens, custom colours over them, and the
// four steppers, kept in memory.
import type { AppearanceSetting, AppearanceView, ColorSet, CssVar, PresetId } from "$lib/ipc/bindings";
import type { Handler } from "../../install";

type Tokens = Record<string, string>;
const names = ["bg", "surface", "surface-2", "surface-3", "line", "line-strong", "text", "muted", "faint", "accent", "accent-fg", "agent", "success", "warning", "danger", "info"];
const table: Record<PresetId, string> = {
  graphite: "0A0C10 11141A 171B23 1F242E 252B36 343C4B E8EBF1 8F98AB 5F687A 2DD4BF 03201C A78BFA 34D399 FBBF24 F87171 60A5FA",
  nord: "2E3440 343B48 3B4252 434C5E 434C5E 4C566A ECEFF4 B4BCCB 7B8698 88C0D0 1D2530 B48EAD A3BE8C EBCB8B BF616A 81A1C1",
  light: "F6F7F9 FFFFFF F1F3F6 E7EAF0 E1E5EB C9D0DA 111520 576073 8A93A3 0D9488 FFFFFF 7C3AED 059669 B45309 DC2626 2563EB",
  contrast: "000000 0A0A0A 151515 222222 9A9A9A D6D6D6 FFFFFF F0F0F0 C4C4C4 FFE466 000000 D4BBFF 5CFF9D FFD23F FF7070 82C8FF",
};
const presetNames: Record<PresetId, string> = { graphite: "Graphite", nord: "Nord", light: "Light", contrast: "High contrast" };

function base(preset: PresetId): Tokens {
  const values = table[preset].split(" ");
  return Object.fromEntries(names.map((name, index) => [name, `#${values[index]}`]));
}

const bounds: Record<AppearanceSetting, { label: string; hint: string; min: number; max: number; step: number; default: number; unit: string }> = {
  "text-size": { label: "Text size", hint: "Ctrl+= larger, Ctrl+- smaller, Ctrl+0 resets.", min: 12, max: 24, step: 1, default: 16, unit: " px" },
  scale: { label: "UI scale", hint: "Zooms the whole window.", min: 75, max: 150, step: 5, default: 100, unit: "%" },
  spacing: { label: "Spacing", hint: "Room inside and between controls.", min: 4, max: 24, step: 2, default: 12, unit: " px" },
  radius: { label: "Corner radius", hint: "How round panels and buttons are.", min: 0, max: 18, step: 1, default: 8, unit: " px" },
};

const prefs = {
  preset: "graphite" as PresetId,
  custom: {} as Partial<Record<PresetId, ColorSet>>,
  values: { "text-size": 16, scale: 100, spacing: 12, radius: 8 } as Record<AppearanceSetting, number>,
  saved: false,
};

function tokensOf(preset: PresetId): Tokens {
  const tokens = base(preset);
  const custom = prefs.custom[preset];
  if (custom) Object.assign(tokens, { bg: custom.background, surface: custom.surface, text: custom.text, accent: custom.accent });
  return tokens;
}

const colorsOf = (tokens: Tokens): ColorSet => ({ background: tokens.bg!, surface: tokens.surface!, text: tokens.text!, accent: tokens.accent! });
const isLight = (tokens: Tokens) => parseInt(tokens.bg!.slice(1, 3), 16) > 128;

function layoutVars(): CssVar[] {
  const spacing = 1 + (prefs.values.spacing - 12) / 48;
  const radius = prefs.values.radius / 8;
  const radii: [string, number][] = [["--radius-sm", 0.25], ["--radius-md", 0.375], ["--radius-lg", 0.5], ["--radius-xl", 0.75], ["--radius-2xl", 1]];
  return [
    { name: "--spacing", value: `${(0.25 * spacing).toFixed(4)}rem` },
    ...radii.map(([name, rem]) => ({ name, value: `${(rem * radius).toFixed(4)}rem` })),
    { name: "--rl-radius-panel", value: `${(12 * radius).toFixed(2)}px` },
  ];
}

function view(): AppearanceView {
  const tokens = tokensOf(prefs.preset);
  return {
    preset: prefs.preset,
    presets: (Object.keys(table) as PresetId[]).map((id) => ({ id, name: presetNames[id], light: isLight(tokensOf(id)), swatch: colorsOf(tokensOf(id)), custom: Boolean(prefs.custom[id]) })),
    colors: colorsOf(tokens),
    custom: Boolean(prefs.custom[prefs.preset]),
    light: isLight(tokens),
    settings: (Object.keys(bounds) as AppearanceSetting[]).map((id) => {
      const b = bounds[id];
      const value = prefs.values[id];
      return { id, label: b.label, hint: b.hint, value, min: b.min, max: b.max, default: b.default, display: `${value}${b.unit}` };
    }),
    vars: [...Object.entries(tokens).map(([name, value]) => ({ name: `--rl-${name}`, value })), ...layoutVars()],
    zoom: (prefs.values["text-size"] / 16) * (prefs.values.scale / 100),
    saved: prefs.saved,
    problem: null,
  };
}

function save(): AppearanceView {
  prefs.saved = true;
  return view();
}

const hex = /^#?[0-9a-fA-F]{6}$/;

export const appearanceHandlers: Record<string, Handler> = {
  appearance_load: () => view(),
  appearance_set_preset: ({ preset }) => {
    prefs.preset = preset as PresetId;
    return save();
  },
  appearance_check_color: ({ text }) => (hex.test((text as string).trim()) ? null : "Enter six hexadecimal digits, like #2DD4BF."),
  appearance_set_colors: ({ colors }) => {
    const set = colors as ColorSet;
    if (!Object.values(set).every((value) => hex.test(value.trim()))) throw "Enter six hexadecimal digits for each colour.";
    const upper = Object.fromEntries(Object.entries(set).map(([key, value]) => [key, `#${value.trim().replace("#", "").toUpperCase()}`])) as ColorSet;
    prefs.custom[prefs.preset] = upper;
    return save();
  },
  appearance_reset_colors: () => {
    delete prefs.custom[prefs.preset];
    return save();
  },
  appearance_adjust: ({ setting, steps }) => {
    const id = setting as AppearanceSetting;
    const b = bounds[id];
    prefs.values[id] = Math.min(b.max, Math.max(b.min, prefs.values[id] + (steps as number) * b.step));
    return save();
  },
  appearance_reset: ({ setting }) => {
    prefs.values[setting as AppearanceSetting] = bounds[setting as AppearanceSetting].default;
    return save();
  },
  appearance_follow_theme: ({ light }) => {
    if (isLight(tokensOf(prefs.preset)) === light) return view();
    prefs.preset = light ? "light" : "graphite";
    return save();
  },
};
