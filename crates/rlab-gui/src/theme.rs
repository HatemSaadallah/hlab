//! Design tokens, fonts and the egui style built from them. See docs/design.md.

use std::sync::Arc;

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke,
    TextStyle, Visuals, vec2,
};
use rlab_core::card::{Kind, Status};
use rlab_core::flow::NodeState;
use rlab_core::playbook::StepKind;
use rlab_core::trace::TraceKind;

use crate::icons;

// Surfaces, from lowest to highest.
pub const BG_BASE: Color32 = Color32::from_rgb(0x0E, 0x0F, 0x12);
pub const BG_PANEL: Color32 = Color32::from_rgb(0x13, 0x14, 0x18);
pub const BG_SURFACE: Color32 = Color32::from_rgb(0x19, 0x1A, 0x1F);
pub const BG_RAISED: Color32 = Color32::from_rgb(0x21, 0x22, 0x2A);
pub const BG_OVERLAY: Color32 = Color32::from_rgb(0x1C, 0x1D, 0x24);
pub const BORDER: Color32 = Color32::from_rgb(0x27, 0x28, 0x30);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x35, 0x37, 0x42);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xE8, 0xE9, 0xED);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xA3, 0xA6, 0xB0);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x6F, 0x73, 0x80);

pub const ACCENT: Color32 = Color32::from_rgb(0x8B, 0x7C, 0xF6);
pub const SUCCESS: Color32 = Color32::from_rgb(0x3F, 0xB2, 0x7F);
pub const INFO: Color32 = Color32::from_rgb(0x4C, 0x9E, 0xFF);
pub const WARNING: Color32 = Color32::from_rgb(0xE3, 0xA2, 0x3B);
pub const DANGER: Color32 = Color32::from_rgb(0xF0, 0x56, 0x5C);
pub const STALE: Color32 = Color32::from_rgb(0xB0, 0x7C, 0xF0);
pub const CYAN: Color32 = Color32::from_rgb(0x3C, 0xC2, 0xC8);

// Older names used across the panels, mapped onto the tokens.
pub const CANVAS_BG: Color32 = BG_BASE;
pub const NODE_BG: Color32 = BG_SURFACE;
pub const EDGE: Color32 = BORDER_STRONG;
pub const TEXT_DIM: Color32 = TEXT_SECONDARY;
pub const SELECTED: Color32 = ACCENT;
pub const GREEN: Color32 = SUCCESS;
pub const BLUE: Color32 = INFO;
pub const RED: Color32 = DANGER;
pub const ORANGE: Color32 = WARNING;
pub const PURPLE: Color32 = STALE;
pub const TEAL: Color32 = CYAN;
pub const GREY: Color32 = TEXT_MUTED;

pub const RADIUS_SM: u8 = 6;
pub const RADIUS_MD: u8 = 8;
pub const RADIUS_LG: u8 = 12;

pub const SEMIBOLD: &str = "semibold";
pub const MEDIUM: &str = "medium";

/// A status colour at the opacity used for pill and badge backgrounds.
pub fn tint(color: Color32) -> Color32 {
    color.gamma_multiply(0.16)
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MEDIUM.into()))
}

/// Fonts, text sizes, spacing and colours for the whole studio.
pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.global_style_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(11.5)),
            (TextStyle::Body, FontId::proportional(13.5)),
            (TextStyle::Button, medium(13.0)),
            (TextStyle::Heading, semibold(19.0)),
            (TextStyle::Monospace, FontId::monospace(12.5)),
        ]
        .into();
        let spacing = &mut style.spacing;
        spacing.item_spacing = vec2(8.0, 6.0);
        spacing.button_padding = vec2(10.0, 5.0);
        spacing.interact_size.y = 26.0;
        spacing.window_margin = Margin::same(14);
        spacing.menu_margin = Margin::same(6);
        spacing.indent = 16.0;
        style.visuals = visuals();
    });
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let faces: [(&str, &'static [u8]); 4] = [
        (
            "inter",
            include_bytes!("../../../assets/fonts/Inter-Regular.ttf"),
        ),
        (
            "inter-medium",
            include_bytes!("../../../assets/fonts/Inter-Medium.ttf"),
        ),
        (
            "inter-semibold",
            include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf"),
        ),
        (
            "phosphor",
            include_bytes!("../../../assets/fonts/Phosphor.ttf"),
        ),
    ];
    for (name, bytes) in faces {
        fonts
            .font_data
            .insert(name.to_string(), Arc::new(FontData::from_static(bytes)));
    }
    let fallbacks = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let family = |first: &str| {
        // Phosphor first: it only has icon codepoints, and Inter has its own glyphs in
        // the same private-use range.
        let mut list = vec!["phosphor".to_string(), first.to_string()];
        list.extend(fallbacks.iter().cloned());
        list
    };
    fonts
        .families
        .insert(FontFamily::Proportional, family("inter"));
    fonts
        .families
        .insert(FontFamily::Name(MEDIUM.into()), family("inter-medium"));
    fonts
        .families
        .insert(FontFamily::Name(SEMIBOLD.into()), family("inter-semibold"));
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        mono.insert(0, "phosphor".to_string());
    }
    fonts
}

fn visuals() -> Visuals {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG_PANEL;
    visuals.window_fill = BG_OVERLAY;
    visuals.extreme_bg_color = BG_BASE;
    visuals.faint_bg_color = BG_SURFACE;
    visuals.code_bg_color = BG_RAISED;
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = WARNING;
    visuals.error_fg_color = DANGER;
    visuals.window_stroke = Stroke::new(1.0, BORDER_STRONG);
    visuals.window_corner_radius = CornerRadius::same(RADIUS_LG);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_MD);
    visuals.window_shadow = Shadow {
        offset: [0, 10],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(140),
    };
    visuals.popup_shadow = Shadow {
        offset: [0, 6],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(120),
    };
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.indent_has_left_vline = false;
    visuals.collapsing_header_frame = false;
    style_widgets(&mut visuals.widgets);
    visuals
}

fn style_widgets(widgets: &mut egui::style::Widgets) {
    let radius = CornerRadius::same(RADIUS_SM);
    let states = [
        (
            &mut widgets.noninteractive,
            BG_SURFACE,
            BORDER,
            TEXT_SECONDARY,
        ),
        (&mut widgets.inactive, BG_RAISED, BORDER, TEXT_PRIMARY),
        (
            &mut widgets.hovered,
            BG_RAISED.gamma_multiply(1.35),
            BORDER_STRONG,
            TEXT_PRIMARY,
        ),
        (
            &mut widgets.active,
            ACCENT.gamma_multiply(0.45),
            ACCENT,
            TEXT_PRIMARY,
        ),
    ];
    for (state, fill, border, text) in states {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, border);
        state.fg_stroke = Stroke::new(1.0, text);
        state.corner_radius = radius;
        state.expansion = 0.0;
    }
    widgets.open = widgets.hovered;
}

pub fn node_color(state: NodeState) -> Color32 {
    match state {
        NodeState::Pending => TEXT_MUTED,
        NodeState::Active => INFO,
        NodeState::Done => SUCCESS,
        NodeState::Failed => DANGER,
        NodeState::NeedsYou => WARNING,
        NodeState::Stale => STALE,
    }
}

pub fn node_state_name(state: NodeState) -> &'static str {
    match state {
        NodeState::Pending => "Pending",
        NodeState::Active => "In progress",
        NodeState::Done => "Done",
        NodeState::Failed => "Failed",
        NodeState::NeedsYou => "Needs you",
        NodeState::Stale => "Stale",
    }
}

pub fn node_state_icon(state: NodeState) -> &'static str {
    match state {
        NodeState::Pending => icons::CIRCLE,
        NodeState::Active => icons::LIGHTNING,
        NodeState::Done => icons::CHECK_CIRCLE,
        NodeState::Failed => icons::X_CIRCLE,
        NodeState::NeedsYou => icons::WARNING,
        NodeState::Stale => icons::HOURGLASS,
    }
}

pub fn status_color(status: Status) -> Color32 {
    match status {
        Status::Plan => TEXT_SECONDARY,
        Status::Implement => INFO,
        Status::Check => CYAN,
        Status::Done => SUCCESS,
        Status::Stale => STALE,
        Status::Blocked => DANGER,
        Status::NeedsYou => WARNING,
        Status::Abandoned => TEXT_MUTED,
    }
}

pub fn status_title(status: Status) -> &'static str {
    match status {
        Status::Plan => "Plan",
        Status::Implement => "Implement",
        Status::Check => "Review",
        Status::Done => "Done",
        Status::Stale => "Stale",
        Status::Blocked => "Blocked",
        Status::NeedsYou => "Needs you",
        Status::Abandoned => "Abandoned",
    }
}

pub fn step_icon(kind: StepKind) -> &'static str {
    match kind {
        StepKind::Work => icons::PENCIL,
        StepKind::Ask => icons::QUESTION,
        StepKind::Run => icons::PLAY,
        StepKind::Gate => icons::HEXAGON,
        StepKind::Check => icons::SEAL_CHECK,
    }
}

pub fn step_kind_name(kind: StepKind) -> &'static str {
    match kind {
        StepKind::Work => "Agent work",
        StepKind::Ask => "Your decision",
        StepKind::Run => "Run",
        StepKind::Gate => "Gate",
        StepKind::Check => "Checker",
    }
}

pub fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Experiment => icons::FLASK,
        Kind::Finetune => icons::BRAIN,
        Kind::Eval => icons::RULER,
        Kind::Data => icons::DATABASE,
        Kind::Sweep => icons::SHUFFLE,
        Kind::Reproduce => icons::ARROWS_CLOCKWISE,
        Kind::Feature => icons::WRENCH,
        Kind::Lit => icons::BOOKS,
    }
}

pub fn kind_color(kind: Kind) -> Color32 {
    match kind {
        Kind::Experiment => ACCENT,
        Kind::Finetune => Color32::from_rgb(0xE8, 0x6F, 0xB4),
        Kind::Eval => CYAN,
        Kind::Data => WARNING,
        Kind::Sweep => INFO,
        Kind::Reproduce => SUCCESS,
        Kind::Feature => TEXT_SECONDARY,
        Kind::Lit => STALE,
    }
}

pub fn event_color(kind: &TraceKind) -> Color32 {
    match kind {
        TraceKind::StepEntered | TraceKind::StepDone => TEXT_MUTED,
        TraceKind::Message { .. } => TEXT_SECONDARY,
        TraceKind::ToolCall { .. } => INFO,
        TraceKind::FileProduced { .. } => CYAN,
        TraceKind::Gate { passed, .. } | TraceKind::Verdict { passed, .. } => {
            if *passed {
                SUCCESS
            } else {
                DANGER
            }
        }
        TraceKind::Question { .. } => WARNING,
        TraceKind::RunStarted { .. } | TraceKind::RunFinished { .. } => STALE,
    }
}

pub fn event_icon(kind: &TraceKind) -> &'static str {
    match kind {
        TraceKind::StepEntered => icons::ARROW_RIGHT,
        TraceKind::StepDone => icons::CHECK,
        TraceKind::Message { .. } => icons::CHAT,
        TraceKind::ToolCall { .. } => icons::TERMINAL,
        TraceKind::FileProduced { .. } => icons::FILE_TEXT,
        TraceKind::Gate { .. } => icons::HEXAGON,
        TraceKind::Verdict { .. } => icons::SEAL_CHECK,
        TraceKind::Question { .. } => icons::QUESTION,
        TraceKind::RunStarted { .. } | TraceKind::RunFinished { .. } => icons::PLAY,
    }
}

/// `HH:MM` in UTC from epoch milliseconds, good enough for a timeline label.
pub fn clock(ts_ms: u64) -> String {
    let seconds_of_day = (ts_ms / 1000) % 86_400;
    format!(
        "{:02}:{:02} UTC",
        seconds_of_day / 3600,
        (seconds_of_day % 3600) / 60
    )
}
