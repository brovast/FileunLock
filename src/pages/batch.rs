use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::label::Label;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, IconName, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::FileunLockApp;
use crate::engine::{format_count, format_duration};

impl FileunLockApp {
    pub(crate) fn render_batch_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let success = theme.success;
        let danger = theme.danger;
        let warning = theme.warning;
        let primary = theme.primary;
        let running = self.batch_running;

        let header = self
            .card(cx)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(self.section_title(IconName::Inbox, "批量队列", cx))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("batch-add")
                                    .icon(IconName::Plus)
                                    .label("添加文件")
                                    .disabled(running)
                                    .on_click(cx.listener(
                                        |this: &mut Self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
                                            this.add_batch_files(window, cx);
                                        },
                                    )),
                            )
                            .child(
                                Button::new("batch-start")
                                    .primary()
                                    .icon(IconName::Play)
                                    .label(if running { "运行中…" } else { "开始队列" })
                                    .disabled(running || self.batch_items.is_empty())
                                    .on_click(cx.listener(
                                        |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                            this.start_batch(cx);
                                        },
                                    )),
                            )
                            .child(
                                Button::new("batch-stop")
                                    .icon(IconName::Square)
                                    .label("停止")
                                    .disabled(!running)
                                    .on_click(cx.listener(
                                        |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                            this.stop_batch(cx);
                                        },
                                    )),
                            )
                            .child(
                                Button::new("batch-clear")
                                    .ghost()
                                    .label("清空")
                                    .disabled(running || self.batch_items.is_empty())
                                    .on_click(cx.listener(
                                        |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                            this.clear_batch(cx);
                                        },
                                    )),
                            ),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child("把多个加密文件加入队列，按当前“恢复”页选择的模式与参数依次处理；队列会自动保存，重启后仍然保留"),
            );

        let rows = self.batch_items.iter().enumerate().map(|(index, item)| {
            let status_color = match item.status.as_str() {
                "已完成" => success,
                "失败" => danger,
                "处理中" => primary,
                "未找到" | "未加密" | "已停止" => warning,
                _ => muted,
            };
            let file_name = std::path::Path::new(&item.path)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| item.path.clone());
            div()
                .id(("batch-row", index))
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(theme.border)
                .child(
                    div()
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(muted)
                        .child(format!("{:02}", index + 1)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_sm().child(file_name))
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(item.path.clone()),
                        )
                        .when(item.result.is_some() || item.message.is_some() || item.attempts > 0, |this| {
                            this.child(
                                div()
                                    .text_xs()
                                    .text_color(if item.result.is_some() { success } else { muted })
                                    .child(match (&item.result, &item.message) {
                                        (Some(pw), _) => format!("密码：{}", pw),
                                        (None, Some(msg)) => msg.clone(),
                                        _ => format!(
                                            "已尝试 {} · 用时 {}",
                                            format_count(item.attempts as u128),
                                            format_duration(item.elapsed_ms as f64 / 1000.0)
                                        ),
                                    }),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(status_color)
                        .child(item.status.clone()),
                )
                .when(!running, |this| {
                    this.child(
                        Button::new(("batch-remove", index))
                            .ghost()
                            .small()
                            .icon(IconName::Close)
                            .on_click(cx.listener(
                                move |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                    this.remove_batch_item(index, cx);
                                },
                            )),
                    )
                })
        });

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_4()
            .p_5()
            .child(header)
            .child(
                self.card(cx)
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(Label::new(format!("队列文件（{}）", self.batch_items.len())).text_sm())
                            .when(running, |this| {
                                this.child(
                                    div()
                                        .text_xs()
                                        .text_color(primary)
                                        .child("批量任务运行中…"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .id("batch-list")
                            .flex()
                            .flex_col()
                            .gap_2()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .on_scroll_wheel(cx.listener(|this: &mut Self, ev: &ScrollEvent, _w: &mut Window, cx: &mut Context<Self>| { this.zoom_scroll(ev, cx); }))
                            .when(self.batch_items.is_empty(), |this| {
                                this.child(
                                    div()
                                        .py_6()
                                        .text_center()
                                        .text_sm()
                                        .text_color(muted)
                                        .child("队列为空，点击右上角“添加文件”开始"),
                                )
                            })
                            .children(rows),
                    ),
            )
            .into_any_element()
    }
}
