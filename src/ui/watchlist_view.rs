use crate::ui::app_shell::AppShell;
use crate::ui::{empty_state, page_header, status_pill, surface_card};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Context, IntoElement, ParentElement as _, SharedString, Styled as _, div};

pub fn render(shell: &AppShell, cx: &mut Context<AppShell>) -> impl IntoElement {
    let state = &shell.state;
    let (foreground, muted_foreground, secondary, secondary_foreground) = {
        let theme = cx.theme();
        (
            theme.foreground,
            theme.muted_foreground,
            theme.secondary,
            theme.secondary_foreground,
        )
    };

    let scan_btn = Button::new("scan-watchlist-btn")
        .secondary()
        .small()
        .icon(IconName::Globe)
        .loading(state.is_scanning_watchlist)
        .label(if state.is_scanning_watchlist {
            "Taranıyor..."
        } else {
            "Şimdi Tara"
        })
        .on_click(cx.listener(|this, _, _, cx| {
            this.scan_watchlist_now(cx);
        }));

    let header = page_header("İzleme Listesi", Some(scan_btn.into_any_element()), cx);

    let add_btn = Button::new("add-watchlist-btn")
        .primary()
        .icon(IconName::Plus)
        .label("Takibe Ekle")
        .on_click(cx.listener(|this, _, _, cx| {
            this.add_watchlist_from_input(cx);
        }));

    let add_card = surface_card(cx)
        .child(
            div()
                .h_flex()
                .w_full()
                .gap_3()
                .items_center()
                .child(
                    div().flex_1().child(
                        Input::new(&shell.watchlist_url_input)
                            .prefix(Icon::new(IconName::Eye).small())
                            .cleanable(true),
                    ),
                )
                .child(add_btn),
        )
        .child(
            Switch::new("wl-include-existing-switch")
                .checked(state.watchlist_include_existing)
                .label("Kanaldaki mevcut videoları da indir")
                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                    this.set_watchlist_include_existing(*checked, cx);
                })),
        );

    let body = if state.watchlist.is_empty() {
        empty_state(
            IconName::Eye,
            "Takip edilen kanal yok",
            "Eklenen kanallar belirlediğiniz aralıkla taranır; yeni videolar otomatik indirilir.",
            cx,
        )
        .into_any_element()
    } else {
        let cards: Vec<_> = state
            .watchlist
            .iter()
            .map(|entry| {
                let id = entry.id;
                let enabled_switch = Switch::new(SharedString::from(format!("wl-sw-{id}")))
                    .checked(entry.enabled)
                    .label(if entry.enabled { "Aktif" } else { "Pasif" })
                    .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                        this.toggle_watchlist_entry(id, *checked, cx);
                    }));

                let interval = entry.interval_minutes;
                let interval_btn = Button::new(SharedString::from(format!("wl-int-{id}")))
                    .outline()
                    .xsmall()
                    .icon(IconName::RefreshCw)
                    .label(format_interval(interval))
                    .tooltip("Tarama aralığını değiştir")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.cycle_watchlist_interval(id, interval, cx);
                    }));
                let last_checked = entry
                    .last_checked_at
                    .map(format_ago)
                    .unwrap_or_else(|| "henüz taranmadı".to_string());

                let remove_btn = Button::new(SharedString::from(format!("wl-del-{id}")))
                    .ghost()
                    .small()
                    .icon(IconName::Delete)
                    .tooltip("Takibi bırak")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.remove_watchlist_entry(id, cx);
                    }));

                surface_card(cx).child(
                    div()
                        .h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_semibold()
                                        .text_color(foreground)
                                        .truncate()
                                        .child(entry.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(muted_foreground)
                                        .truncate()
                                        .child(format!("Son tarama: {last_checked}")),
                                ),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_3()
                                .when(entry.new_items_found > 0, |this| {
                                    this.child(status_pill(
                                        format!("{} yeni", entry.new_items_found),
                                        secondary,
                                        secondary_foreground,
                                    ))
                                })
                                .child(interval_btn)
                                .child(enabled_switch)
                                .child(remove_btn),
                        ),
                )
            })
            .collect();

        div().v_flex().w_full().gap_3().children(cards).into_any_element()
    };

    div()
        .v_flex()
        .w_full()
        .gap_5()
        .child(header)
        .child(add_card)
        .child(body)
}

fn format_interval(minutes: u32) -> String {
    match minutes {
        m if m >= 1440 && m % 1440 == 0 => format!("{} gün", m / 1440),
        m if m >= 60 && m % 60 == 0 => format!("{} sa", m / 60),
        m => format!("{m} dk"),
    }
}

fn format_ago(unix_secs: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(unix_secs);
    let diff = (now - unix_secs).max(0);
    match diff {
        d if d < 60 => "az önce".to_string(),
        d if d < 3600 => format!("{} dk önce", d / 60),
        d if d < 86_400 => format!("{} sa önce", d / 3600),
        d => format!("{} gün önce", d / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::format_interval;

    #[test]
    fn formats_watchlist_intervals() {
        assert_eq!(format_interval(30), "30 dk");
        assert_eq!(format_interval(180), "3 sa");
        assert_eq!(format_interval(1440), "1 gün");
    }
}
