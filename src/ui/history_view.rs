use crate::ui::app_shell::AppShell;
use crate::ui::{empty_state, page_header, status_pill, surface_card};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::{Context, IntoElement, ParentElement as _, SharedString, Styled as _, div};
use std::path::PathBuf;

pub fn render(shell: &AppShell, cx: &mut Context<AppShell>) -> impl IntoElement {
    let state = &shell.state;
    let (
        foreground,
        muted_foreground,
        secondary,
        secondary_foreground,
    ) = {
        let theme = cx.theme();
        (
            theme.foreground,
            theme.muted_foreground,
            theme.secondary,
            theme.secondary_foreground,
        )
    };

    let clear_btn = (!state.history.is_empty()).then(|| {
        Button::new("clear-history-btn")
            .secondary()
            .small()
            .icon(IconName::Delete)
            .label("Geçmişi Temizle")
            .on_click(cx.listener(|this, _, _, cx| {
                this.clear_history(cx);
            }))
            .into_any_element()
    });

    let header = page_header("İndirme Geçmişi", clear_btn, cx);

    let output_dir_open = state.output_dir.clone();
    let open_dir_btn = Button::new("hist-open-dir-btn")
        .ghost()
        .small()
        .icon(IconName::FolderOpen)
        .label("Klasörü Aç")
        .on_click(cx.listener(move |this, _, _, cx| {
            this.open_path_in_explorer(output_dir_open.clone(), cx);
        }));

    let search_bar = surface_card(cx).child(
        div()
            .h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div().flex_1().child(
                    Input::new(&shell.history_search_input)
                        .prefix(Icon::new(IconName::Search).small())
                        .cleanable(true),
                ),
            )
            .child(open_dir_btn),
    );

    let body = if state.history.is_empty() {
        empty_state(
            IconName::HardDrive,
            "Kayıt bulunamadı",
            "Tamamlanan indirmeler burada listelenir.",
            cx,
        )
        .into_any_element()
    } else {
        let rows: Vec<_> = state
            .history
            .iter()
            .map(|item| {
                let id = item.id;
                let url = item.url.clone();
                let title = item.title.clone();
                let channel = item.channel.clone();
                let reveal_target = item
                    .file_path
                    .as_ref()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(&item.output_dir));

                let open_explorer_btn = Button::new(SharedString::from(format!("hist-open-{id}")))
                    .ghost()
                    .small()
                    .icon(IconName::FolderOpen)
                    .tooltip("Gezginde göster")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_path_in_explorer(reveal_target.clone(), cx);
                    }));

                let redownload_btn = Button::new(SharedString::from(format!("hist-dl-{id}")))
                    .secondary()
                    .small()
                    .icon(IconName::ArrowDown)
                    .tooltip("Tekrar indir")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.redownload_history_item(
                            url.clone(),
                            title.clone(),
                            channel.clone(),
                            cx,
                        );
                    }));

                let delete_btn = Button::new(SharedString::from(format!("hist-del-{id}")))
                    .ghost()
                    .small()
                    .icon(IconName::Close)
                    .tooltip("Geçmişten sil")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.delete_history_item(id, cx);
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
                                        .child(item.title.clone()),
                                )
                                .child(
                                    div()
                                        .h_flex()
                                        .gap_2()
                                        .text_xs()
                                        .text_color(muted_foreground)
                                        .child(item.channel.clone()),
                                ),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_2()
                                .child(status_pill(
                                    item.quality.clone(),
                                    secondary,
                                    secondary_foreground,
                                ))
                                .child(open_explorer_btn)
                                .child(redownload_btn)
                                .child(delete_btn),
                        ),
                )
            })
            .collect();

        div().v_flex().w_full().gap_3().children(rows).into_any_element()
    };

    div()
        .v_flex()
        .w_full()
        .gap_5()
        .child(header)
        .child(search_bar)
        .child(body)
}
