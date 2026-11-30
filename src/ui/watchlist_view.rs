use crate::ui::app_shell::AppShell;
use crate::ui::{empty_state, page_header, status_pill, surface_card};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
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

    let header = page_header(
        "İzleme Listesi",
        "Takip edilen YouTube kanalları ve oynatma listeleri her 15 dakikada bir SQLite arşiv kontrolüyle taranır.",
        Some(scan_btn.into_any_element()),
        cx,
    );

    let add_btn = Button::new("add-watchlist-btn")
        .primary()
        .icon(IconName::Plus)
        .label("Takibe Ekle")
        .on_click(cx.listener(|this, _, _, cx| {
            this.add_watchlist_from_input(cx);
        }));

    let add_card = surface_card(cx).child(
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
    );

    let body = if state.watchlist.is_empty() {
        empty_state(
            IconName::Eye,
            "Henüz takip edilen kanal yok",
            "Eklediğiniz kanallar arka planda taranır; yalnızca daha önce indirilmemiş videolar otomatik olarak kuyruğa alınır.",
            "SQLite Arşiv Tekilleştirme Etkin",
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

                let remove_btn = Button::new(SharedString::from(format!("wl-del-{id}")))
                    .ghost()
                    .small()
                    .icon(IconName::Delete)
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
                                        .child(entry.url.clone()),
                                ),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_3()
                                .child(status_pill(
                                    format!("{} yeni · {} dk", entry.new_items_found, entry.interval_minutes),
                                    secondary,
                                    secondary_foreground,
                                ))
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
