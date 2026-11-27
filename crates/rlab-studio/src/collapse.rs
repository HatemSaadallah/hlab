//! Collapsing panels and sections to free up space: the workflow list and the chat fold
//! into narrow rails, and the graph, a substep's activity, the workflow summary and each
//! major step's group fold under their headers.

use std::collections::HashSet;

use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::*;

use crate::Studio;

/// What is folded away right now.
#[derive(Default)]
pub struct Panels {
    pub list: bool,
    pub chat: bool,
    pub graph: bool,
    pub feed: bool,
    pub summary_open: bool,
    /// Major steps whose substeps are hidden in the workflow list.
    pub groups: HashSet<String>,
}

/// Which side a collapsed panel's rail sits on.
#[derive(Clone, Copy)]
pub enum Side {
    Left,
    Right,
}

impl Studio {
    /// A collapsed panel: a narrow strip with its name, an optional live marker, and a
    /// button that opens it again.
    pub fn rail(
        &self,
        side: Side,
        label: &'static str,
        marker: Option<AnyElement>,
        expand: fn(&mut Panels),
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = cx.theme();
        let arrow = match side {
            Side::Left => "»",
            Side::Right => "«",
        };
        let rail = div()
            .v_flex()
            .items_center()
            .gap_3()
            .w(px(40.))
            .flex_shrink_0()
            .h_full()
            .py_3()
            .bg(theme.sidebar)
            .border_color(theme.border)
            .child(
                Button::new(SharedString::from(format!("expand-{label}")))
                    .ghost()
                    .small()
                    .label(arrow)
                    .tooltip(format!("Show the {}", label.to_lowercase()))
                    .on_click(cx.listener(move |studio, _, _, cx| {
                        expand(&mut studio.panels);
                        cx.notify();
                    })),
            )
            .children(marker)
            .child(
                div().text_xs().text_color(theme.muted_foreground).child(
                    label
                        .chars()
                        .map(String::from)
                        .collect::<Vec<_>>()
                        .join("\n"),
                ),
            );
        match side {
            Side::Left => rail.border_r_1(),
            Side::Right => rail.border_l_1(),
        }
    }

    /// A clickable header that folds the section under it.
    pub fn section_header(
        &self,
        id: &str,
        title: impl IntoElement,
        collapsed: bool,
        toggle: impl Fn(&mut Panels) + 'static,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        div()
            .id(SharedString::from(format!("section-{id}")))
            .h_flex()
            .gap_2()
            .items_center()
            .cursor_pointer()
            .rounded_md()
            .hover(|style| style.bg(theme.muted))
            .child(
                div()
                    .w(px(14.))
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(if collapsed { "▸" } else { "▾" }),
            )
            .child(title)
            .on_click(cx.listener(move |studio, _, _, cx| {
                toggle(&mut studio.panels);
                cx.notify();
            }))
    }

    /// The button that folds a whole side panel into its rail.
    pub fn collapse_button(
        &self,
        label: &'static str,
        side: Side,
        collapse: fn(&mut Panels),
        cx: &mut Context<Self>,
    ) -> Button {
        let arrow = match side {
            Side::Left => "«",
            Side::Right => "»",
        };
        Button::new(SharedString::from(format!("collapse-{label}")))
            .ghost()
            .small()
            .label(arrow)
            .tooltip(format!("Hide the {}", label.to_lowercase()))
            .on_click(cx.listener(move |studio, _, _, cx| {
                collapse(&mut studio.panels);
                cx.notify();
            }))
    }
}
