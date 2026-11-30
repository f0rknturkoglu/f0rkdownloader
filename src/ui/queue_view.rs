use crate::engine::queue::{format_bytes, format_eta, format_speed};
use crate::engine::ytdlp::DownloadStatus;
use crate::ui::app_shell::AppShell;
use crate::ui::{empty_state, page_header, status_pill, surface_card};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _, StyledExt as _, v_virtual_list};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Context, IntoElement, ParentElement as _, SharedString, Styled as _, div, px, size};
use std::rc::Rc;

pub fn render(shell: &AppShell, cx: &mut Context<AppShell>) -> impl IntoElement {
    let state = &shell.state;
    let active_count = state.active_count();
    let queued_count = state.queued_count();
    let completed_count = state.completed_count();
    let total_speed = format_speed(Some(state.total_speed_bytes_per_sec()));
    let has_finished = state.queue.iter().any(|i| i.status.is_terminal());

    let clear_btn = if has_finished {
        Some(
            Button::new("clear-finished-btn")
                .secondary()
                .small()
                .label("Bitenleri Temizle")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.clear_finished_tasks(cx);
                }))
                .into_any_element(),
        )
    } else {
        None
    };

    let header = page_header("İndirme Kuyruğu", clear_btn, cx);
    let power = state.power_mode;

    let metrics_row = div()
        .h_flex()
        .w_full()
        .gap_3()
        .child(metric_card("Aktif İndirme", active_count.to_string(), cx))
        .child(metric_card("Sırada Bekleyen", queued_count.to_string(), cx))
        .child(metric_card("Tamamlanan", completed_count.to_string(), cx))
        .child(metric_card("Toplam Hız", total_speed, cx));

    let body = if state.queue.is_empty() {
        empty_state(
            IconName::GalleryVerticalEnd,
            "Kuyruk boş",
            "İndir sekmesinden bir video başlattığınızda burada görünecek.",
            cx,
        )
        .into_any_element()
    } else {
        // Hata satırı olan kartlar daha yüksek; sabit yükseklik kartları üst üste bindiriyordu.
        let item_sizes = Rc::new(
            state
                .queue
                .iter()
                .map(|i| {
                    let h = if i.error_message.is_some() { 152. } else { 128. };
                    size(px(900.), px(h))
                })
                .collect::<Vec<_>>(),
        );
        div()
            .flex_1()
            .w_full()
            .min_h_0()
            .child(
                v_virtual_list(cx.entity(), "queue-virtual-list", item_sizes, |shell, range, _window, cx| {
                    let mut cards = Vec::with_capacity(range.len());
                    for ix in range {
                        cards.push(render_queue_card(shell, ix, cx));
                    }
                    cards
                })
                .track_scroll(&shell.queue_scroll_handle),
            )
            .into_any_element()
    };

    div()
        .v_flex()
        .flex_1()
        .w_full()
        .min_h_0()
        .gap_4()
        .child(header)
        .when(power && !state.queue.is_empty(), |this| this.child(metrics_row))
        .child(body)
}

fn render_queue_card(
    shell: &AppShell,
    ix: usize,
    cx: &mut Context<AppShell>,
) -> impl IntoElement + use<> {
    let (
        foreground,
        muted_foreground,
        secondary,
        secondary_foreground,
        success,
        success_foreground,
        warning,
        warning_foreground,
        danger,
        danger_foreground,
        primary,
        primary_foreground,
    ) = {
        let theme = cx.theme();
        (
            theme.foreground,
            theme.muted_foreground,
            theme.secondary,
            theme.secondary_foreground,
            theme.success,
            theme.success_foreground,
            theme.warning,
            theme.warning_foreground,
            theme.danger,
            theme.danger_foreground,
            theme.primary,
            theme.primary_foreground,
        )
    };

    let item = &shell.state.queue[ix];
    let task_id = item.id;
    let status = item.status;

    let (pill_bg, pill_fg) = match status {
        DownloadStatus::Completed => (success, success_foreground),
        DownloadStatus::Failed => (danger, danger_foreground),
        DownloadStatus::Paused => (warning, warning_foreground),
        DownloadStatus::Downloading | DownloadStatus::PostProcessing => {
            (primary, primary_foreground)
        }
        _ => (secondary, secondary_foreground),
    };

    let bytes_text = match (item.downloaded_bytes, item.total_bytes) {
        (Some(dl), Some(total)) if total > 0 => {
            format!("{} / {}", format_bytes(dl), format_bytes(total))
        }
        (Some(dl), _) => format_bytes(dl),
        _ => String::new(),
    };
    let speed_text = format_speed(item.speed_bytes_per_sec);
    let eta_text = format_eta(item.eta_seconds);
    let percent_text = format!("{:.1}%", item.percent);

    let action_button = match status {
        DownloadStatus::Downloading | DownloadStatus::Queued | DownloadStatus::FetchingMetadata => {
            Some(
                Button::new(SharedString::from(format!("pause-{task_id}")))
                    .secondary()
                    .small()
                    .icon(IconName::Pause)
                    .label("Duraklat")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pause_task(task_id, cx);
                    })),
            )
        }
        DownloadStatus::Paused | DownloadStatus::Failed | DownloadStatus::Cancelled => Some(
            Button::new(SharedString::from(format!("resume-{task_id}")))
                .primary()
                .small()
                .icon(IconName::Play)
                .label(if status == DownloadStatus::Failed {
                    "Tekrar Dene"
                } else {
                    "Devam Et"
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.resume_task(task_id, cx);
                })),
        ),
        _ => None,
    };

    let promote_button = if shell.state.power_mode && status == DownloadStatus::Queued {
        Some(
            Button::new(SharedString::from(format!("promote-{task_id}")))
                .secondary()
                .small()
                .icon(IconName::ArrowUp)
                .tooltip("Öne al")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.promote_task(task_id, cx);
                })),
        )
    } else {
        None
    };

    let cancel_button = if !status.is_terminal() {
        Some(
            Button::new(SharedString::from(format!("cancel-{task_id}")))
                .ghost()
                .small()
                .icon(IconName::Close)
                .tooltip("İptal et")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.cancel_task(task_id, cx);
                })),
        )
    } else {
        None
    };

    let stage_note = item.stage_note.clone();
    let error_msg = item.error_message.clone();
    let preset_label = item.request.quality_preset.label();

    div().w_full().pb_3().child(
        surface_card(cx)
            .gap_2()
            .child(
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
                                    .child(item.channel.clone())
                                    .child("·")
                                    .child(preset_label)
                                    .when_some(stage_note, |this, note| {
                                        this.child("·").child(note)
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(status_pill(status.label(), pill_bg, pill_fg))
                            .when_some(promote_button, |this, btn| this.child(btn))
                            .when_some(action_button, |this, btn| this.child(btn))
                            .when_some(cancel_button, |this, btn| this.child(btn)),
                    ),
            )
            .child(
                Progress::new(SharedString::from(format!("progress-{task_id}")))
                    .value(item.percent)
                    .loading(status == DownloadStatus::PostProcessing),
            )
            .child(
                div()
                    .h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .text_xs()
                    .text_color(muted_foreground)
                    .child(
                        div()
                            .h_flex()
                            .gap_3()
                            .child(percent_text)
                            .when(!bytes_text.is_empty(), |this| {
                                this.child("·").child(bytes_text)
                            }),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_3()
                            .child(speed_text)
                            .child("·")
                            .child(format!("Kalan: {eta_text}")),
                    ),
            )
            .when_some(error_msg, |this, err| {
                this.child(
                    div()
                        .text_xs()
                        .text_color(danger)
                        .truncate()
                        .child(err),
                )
            }),
    )
}

fn metric_card(
    label: &'static str,
    value: impl Into<SharedString>,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    let theme = cx.theme();
    surface_card(cx)
        .flex_1()
        .gap_1()
        .child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(label),
        )
        .child(
            div()
                .text_lg()
                .font_semibold()
                .text_color(theme.foreground)
                .child(value.into()),
        )
}
