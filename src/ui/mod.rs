pub mod app_shell;
pub mod download_view;
pub mod history_view;
pub mod queue_view;
pub mod settings_view;
pub mod watchlist_view;

use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{App, Div, Hsla, ParentElement as _, Styled as _, div, px};

/// Tüm görünümlerde tutarlı sayfa başlığı oluşturur.
pub fn page_header(
    title: &'static str,
    subtitle: &'static str,
    action: Option<gpui_kit::AnyElement>,
    cx: &App,
) -> Div {
    let theme = cx.theme();
    div()
        .h_flex()
        .w_full()
        .items_center()
        .justify_between()
        .pb_4()
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .v_flex()
                .gap_1()
                .child(
                    div()
                        .text_xl()
                        .font_semibold()
                        .text_color(theme.foreground)
                        .child(title),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(subtitle),
                ),
        )
        .when_some(action, |this, el| this.child(el))
}

/// Standart koyu tema yüzey kartı konteyneri.
pub fn surface_card(cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .v_flex()
        .w_full()
        .p_4()
        .gap_3()
        .rounded(theme.radius)
        .bg(theme.group_box)
        .border_1()
        .border_color(theme.border)
}

/// Küçük durum rozeti (badge/pill) oluşturur.
pub fn status_pill(label: impl Into<gpui_kit::SharedString>, accent: Hsla, fg: Hsla) -> Div {
    div()
        .h_flex()
        .items_center()
        .px_2()
        .py(px(3.))
        .rounded(px(999.))
        .bg(accent)
        .text_xs()
        .font_medium()
        .text_color(fg)
        .child(label.into())
}

/// Boş durum (empty state) kartı oluşturur.
pub fn empty_state(
    icon: IconName,
    title: &'static str,
    description: &'static str,
    phase_note: &'static str,
    cx: &App,
) -> Div {
    let theme = cx.theme();
    surface_card(cx)
        .items_center()
        .justify_center()
        .py_12()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(48.))
                .rounded(px(12.))
                .bg(theme.secondary)
                .text_color(theme.muted_foreground)
                .child(Icon::new(icon).large()),
        )
        .child(
            div()
                .text_base()
                .font_semibold()
                .text_color(theme.foreground)
                .child(title),
        )
        .child(
            div()
                .max_w(px(460.))
                .text_sm()
                .text_center()
                .text_color(theme.muted_foreground)
                .child(description),
        )
        .child(status_pill(
            phase_note,
            theme.secondary,
            theme.secondary_foreground,
        ))
}
