//! Plan usage, session model and effort, and the choices offered when the usage limit
//! runs out: continuing on one of the two other backends until the limit resets, or
//! snoozing until it does.

use gpui_kit::component::button::*;
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::agents::AgentCommand;
use rlab_app::agents::live::{LiveSession, unix_now};
use rlab_core::agent::Usage;
use rlab_core::types::{AgentBackend, Effort, Model};

use crate::Studio;

pub fn countdown(until: u64) -> String {
    let left = until.saturating_sub(unix_now());
    format!("{}h {:02}m", left / 3600, (left % 3600) / 60)
}

fn meter(id: &'static str, label: &'static str, fraction: Option<f64>, cx: &App) -> Option<Div> {
    let fraction = fraction?.clamp(0.0, 1.0);
    let theme = cx.theme();
    let color = match fraction {
        f if f >= 0.95 => theme.danger,
        f if f >= 0.75 => theme.warning,
        _ => theme.success,
    };
    Some(
        div()
            .v_flex()
            .items_center()
            .gap_1()
            .child(
                ProgressCircle::new(id)
                    .with_size(px(76.))
                    .accessibility_label(format!("{label} usage"))
                    .color(color)
                    .value((fraction * 100.0) as f32)
                    .child(div().text_sm().child(format!("{:.0}%", fraction * 100.0))),
            )
            .child(div().text_xs().child(label)),
    )
}

pub fn usage_meters(usage: &Usage, cx: &App) -> Div {
    let mut row = div().h_flex().items_center().gap_5().flex_wrap();
    row = row.children(meter("usage-5h", "5-hour", usage.five_hour, cx));
    row = row.children(meter("usage-7d", "7-day", usage.seven_day, cx));
    if usage.five_hour.is_none() && usage.seven_day.is_none() {
        row = row.child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("Usage limits have not been reported yet."),
        );
    }
    if usage.resets_at > 0
        && let Some(local_time) = rlab_app::time::local_clock(usage.resets_at)
    {
        row = row.child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(format!(
                    "resets at {local_time} (in {})",
                    countdown(usage.resets_at)
                )),
        );
    }
    row
}

impl Studio {
    /// Buttons that switch the running session to another model or effort.
    pub fn session_choices(&self, card: &str, live: &LiveSession, cx: &mut Context<Self>) -> Div {
        let mut stack = div().v_flex().gap_1();
        if live.backend() == AgentBackend::Claude {
            let mut models = div().h_flex().gap_1().flex_wrap().text_xs().child("Model");
            for model in Model::CHOICES {
                let selected = model == live.config.model;
                let id = format!("model-{}", model.as_str());
                models = models.child(self.choice_button(
                    card,
                    id,
                    model.label().to_string(),
                    selected,
                    AgentCommand::SwitchModel(model),
                    cx,
                ));
            }
            stack = stack.child(models);
        }
        // AGY takes no effort setting.
        if live.backend() == AgentBackend::Agy {
            return stack;
        }
        let mut efforts = div().h_flex().gap_1().flex_wrap().text_xs().child("Effort");
        for effort in Effort::ALL {
            efforts = efforts.child(self.choice_button(
                card,
                format!("effort-{}", effort.as_str()),
                effort.label().to_string(),
                effort == live.config.effort,
                AgentCommand::SwitchEffort(effort),
                cx,
            ));
        }
        stack.child(efforts)
    }

    fn choice_button(
        &self,
        card: &str,
        id: String,
        label: String,
        selected: bool,
        command: AgentCommand,
        cx: &mut Context<Self>,
    ) -> Button {
        let card = card.to_owned();
        let button = Button::new(SharedString::from(id)).small().label(label);
        if selected {
            return button.primary();
        }
        button.on_click(cx.listener(move |studio, _, _, cx| {
            studio.workspace.command(&card, command.clone());
            cx.notify();
        }))
    }

    /// The banner shown while the usage limit is reached or the session is snoozed.
    pub fn limit_banner(&self, card: &str, live: &LiveSession, cx: &mut Context<Self>) -> Div {
        let warning = cx.theme().warning;
        let banner = div()
            .v_flex()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(warning)
            .bg(warning.opacity(0.12));
        if let Some(until) = live.snooze_until {
            return banner
                .child(format!(
                    "Snoozed. The session resumes by itself in {}.",
                    countdown(until)
                ))
                .child(self.limit_button(
                    card,
                    "cancel-snooze",
                    "Cancel snooze",
                    || AgentCommand::CancelSnooze,
                    cx,
                ));
        }
        let current = live.backend();
        let resets_at = live.usage.map_or(0, |usage| usage.resets_at);
        let reset = rlab_app::time::local_clock(resets_at)
            .filter(|_| resets_at > 0)
            .map(|local_time| format!(" It resets at {local_time} (in {}).", countdown(resets_at)))
            .unwrap_or_default();
        banner
            .child(div().font_semibold().child(format!(
                "Your {} usage limit is reached.{reset}",
                current.label()
            )))
            .child(self.continue_with_box(card, current, resets_at, cx))
    }

    /// "Continue with Codex" (or AGY), and snoozing until the limit resets.
    fn continue_with_box(
        &self,
        card: &str,
        current: AgentBackend,
        resets_at: u64,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = cx.theme();
        let (border, secondary, muted) = (theme.border, theme.secondary, theme.muted_foreground);
        let [first, second] = current.others();
        let detail = handoff_detail(current);
        let mut actions = div().h_flex().gap_2().flex_wrap().pt_1();
        for (index, target) in [first, second].into_iter().enumerate() {
            actions = actions.child(self.continue_with_button(card, target, index == 0, cx));
        }
        let snooze = self
            .limit_button(
                card,
                "snooze-until-reset",
                "Snooze until reset",
                || AgentCommand::Snooze,
                cx,
            )
            .disabled(resets_at == 0);
        div()
            .v_flex()
            .gap_1()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(border)
            .bg(secondary)
            .child(div().text_sm().font_semibold().child(format!(
                "Continue with {} or {}",
                first.label(),
                second.label()
            )))
            .child(div().text_xs().text_color(muted).child(detail))
            .child(actions.child(snooze))
    }

    fn continue_with_button(
        &self,
        card: &str,
        target: AgentBackend,
        primary: bool,
        cx: &mut Context<Self>,
    ) -> Button {
        let card_id = card.to_owned();
        let id = format!("continue-with-{}", target.as_str());
        let button = Button::new(SharedString::from(id)).label(format!("Use {}", target.label()));
        let button = if primary { button.primary() } else { button };
        button.on_click(cx.listener(move |studio, _, _, cx| {
            studio
                .workspace
                .command(&card_id, AgentCommand::ContinueWith(target));
            studio.reload_status_bar();
            cx.notify();
        }))
    }

    fn limit_button(
        &self,
        card: &str,
        id: &'static str,
        label: &'static str,
        command: impl Fn() -> AgentCommand + 'static,
        cx: &mut Context<Self>,
    ) -> Button {
        let card = card.to_owned();
        Button::new(id)
            .label(label)
            .on_click(cx.listener(move |studio, _, _, cx| {
                studio.workspace.command(&card, command());
                cx.notify();
            }))
    }
}

/// What "Continue with" does, in the banner.
fn handoff_detail(current: AgentBackend) -> String {
    let [first, second] = current.others();
    format!(
        "This substep and every other agent on {current} that reached the limit carry on \
         with {} or {}, with a handoff. Agents that start before {current} resets follow; \
         afterwards they go back to {current}.",
        first.label(),
        second.label(),
        current = current.label(),
    )
}
