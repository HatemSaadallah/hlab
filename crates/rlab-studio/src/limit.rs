//! Plan usage, session model and effort, and the choices offered when the usage limit
//! runs out: another model, API billing, or snoozing until the limit resets.

use gpui_kit::component::button::*;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::*;
use gpui_kit::*;
use rlab_app::agents::live::{LiveSession, unix_now};
use rlab_app::agents::{AgentCommand, EFFORTS, MODELS, api_key};
use rlab_core::agent::Usage;

use crate::Studio;

pub struct LimitForm {
    api_key: Entity<InputState>,
    key_command: Entity<InputState>,
}

impl LimitForm {
    pub fn new(window: &mut Window, cx: &mut Context<Studio>) -> Self {
        Self {
            api_key: cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder("sk-ant-… API key")
            }),
            key_command: cx.new(|cx| {
                InputState::new(window, cx).placeholder("or a command that prints the key")
            }),
        }
    }
}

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
    if usage.resets_at > 0 {
        if let Some(local_time) = rlab_app::time::local_clock(usage.resets_at) {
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
    }
    row
}

impl Studio {
    /// Buttons that switch the running session to another model or effort.
    pub fn session_choices(&self, card: &str, live: &LiveSession, cx: &mut Context<Self>) -> Div {
        let current_model = live.config.model.as_deref().unwrap_or(MODELS[0]);
        let current_effort = live.config.effort.as_deref().unwrap_or(EFFORTS[0]);
        let mut models = div().h_flex().gap_1().flex_wrap().text_xs().child("Model");
        for model in MODELS {
            models = models.child(self.choice_button(
                card,
                "model",
                model,
                model == current_model,
                AgentCommand::SwitchModel,
                cx,
            ));
        }
        let mut efforts = div().h_flex().gap_1().flex_wrap().text_xs().child("Effort");
        for effort in EFFORTS {
            efforts = efforts.child(self.choice_button(
                card,
                "effort",
                effort,
                effort == current_effort,
                AgentCommand::SwitchEffort,
                cx,
            ));
        }
        div().v_flex().gap_1().child(models).child(efforts)
    }

    fn choice_button(
        &self,
        card: &str,
        group: &str,
        value: &'static str,
        selected: bool,
        command: fn(String) -> AgentCommand,
        cx: &mut Context<Self>,
    ) -> Button {
        let card = card.to_owned();
        let button = Button::new(SharedString::from(format!("{group}-{value}")))
            .small()
            .label(value);
        if selected {
            return button.primary();
        }
        button.on_click(cx.listener(move |studio, _, _, cx| {
            studio.workspace.command(&card, command(value.to_owned()));
            cx.notify();
        }))
    }

    /// The banner shown while the usage limit is reached or the session is snoozed.
    pub fn limit_banner(&self, card: &str, live: &LiveSession, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let banner = div()
            .v_flex()
            .gap_2()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(theme.warning)
            .bg(theme.warning.opacity(0.12));
        if let Some(until) = live.snooze_until {
            return banner
                .child(format!(
                    "Snoozed. The session resumes by itself in {}.",
                    countdown(until)
                ))
                .child(self.limit_button(
                    card,
                    "Cancel snooze",
                    || AgentCommand::CancelSnooze,
                    cx,
                ));
        }
        let resets_at = live.usage.map_or(0, |usage| usage.resets_at);
        let reset = rlab_app::time::local_clock(resets_at)
            .filter(|_| resets_at > 0)
            .map(|local_time| format!(" It resets at {local_time} (in {}).", countdown(resets_at)))
            .unwrap_or_default();
        let mut billing = div().h_flex().gap_2().flex_wrap();
        if let Some(saved) = api_key::saved_helper() {
            billing = billing.child(self.limit_button(
                card,
                "Use saved API key (billed)",
                move || AgentCommand::UseApi {
                    key: String::new(),
                    key_command: saved.clone(),
                },
                cx,
            ));
        }
        let card_id = card.to_owned();
        billing = billing.child(
            Button::new("use-api-key")
                .label("Use API key (billed)")
                .on_click(cx.listener(move |studio, _, window, cx| {
                    let key = studio.limit.api_key.read(cx).value().trim().to_owned();
                    let key_command = studio.limit.key_command.read(cx).value().trim().to_owned();
                    if key.is_empty() && key_command.is_empty() {
                        studio.workspace.error =
                            Some("Enter an API key or a command that prints one.".into());
                    } else {
                        studio
                            .workspace
                            .command(&card_id, AgentCommand::UseApi { key, key_command });
                        studio
                            .limit
                            .api_key
                            .update(cx, |input, cx| input.set_value("", window, cx));
                    }
                    cx.notify();
                })),
        );
        let mut snooze = self.limit_button(card, "Snooze until reset", || AgentCommand::Snooze, cx);
        if resets_at == 0 {
            snooze = snooze.disabled(true);
        }
        banner
            .child(format!("Your Claude usage limit is reached.{reset}"))
            .child("Switch the model above, bill an API key, or wait:")
            .child(Input::new(&self.limit.api_key))
            .child(Input::new(&self.limit.key_command))
            .child(billing.child(snooze))
    }

    fn limit_button(
        &self,
        card: &str,
        label: &'static str,
        command: impl Fn() -> AgentCommand + 'static,
        cx: &mut Context<Self>,
    ) -> Button {
        let card = card.to_owned();
        Button::new(label)
            .label(label)
            .on_click(cx.listener(move |studio, _, _, cx| {
                studio.workspace.command(&card, command());
                cx.notify();
            }))
    }
}
