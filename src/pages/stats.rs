use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::label::Label;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, IconName, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::FileunLockApp;
use crate::engine::{format_count, format_duration};

impl FileunLockApp {
    pub(crate) fn render_stats_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let success = theme.success;
        let danger = theme.danger;

        let total = self.history.len();
        let ok = self.history.iter().filter(|r| r.success).count();
        let rate = if total > 0 {
            ok as f64 / total as f64 * 100.0
        } else {
            0.0
        };

        let summary = self
            .card(cx)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(self.section_title(IconName::ChartPie, "统计", cx))
                    .child(
                        Button::new("stats-clear")
                            .ghost()
                            .small()
                            .label("清空记录")
                            .disabled(total == 0)
                            .on_click(cx.listener(
                                |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                    crate::stats::clear_history();
                                    this.history.clear();
                                    cx.notify();
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_3()
                    .child(self.stat_block("总任务数", total.to_string(), cx))
                    .child(self.stat_block("成功数", ok.to_string(), cx))
                    .child(self.stat_block("失败 / 未找到", (total - ok).to_string(), cx))
                    .child(self.stat_block("成功率", format!("{:.1}%", rate), cx)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child("记录最近 100 条恢复历史（文件、模式、结果、尝试次数与耗时）"),
            );

        let rows = self.history.iter().enumerate().map(|(i, r)| {
            div()
                .id(("stats-row", i))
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
                        .w(px(150.))
                        .text_xs()
                        .text_color(muted)
                        .child(r.time.clone()),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_sm().child(r.file.clone()))
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(format!(
                                    "{} · {} · 尝试 {} · {}",
                                    r.format,
                                    r.mode,
                                    format_count(r.attempts as u128),
                                    format_duration(r.duration_ms as f64 / 1000.0)
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_end()
                        .gap_1()
                        .flex_shrink_0()
                        .child(
                            div()
                                .text_xs()
                                .text_color(if r.success { success } else { danger })
                                .child(if r.success { "成功" } else { "未找到" }),
                        )
                        .when_some(r.password.clone(), |this, pw| {
                            this.child(
                                div()
                                    .text_xs()
                                    .font_family("Consolas")
                                    .text_color(success)
                                    .child(pw),
                            )
                        }),
                )
        });

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_4()
            .p_5()
            .child(summary)
            .child(
                self.card(cx)
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("stats-list")
                            .flex()
                            .flex_col()
                            .gap_2()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .on_scroll_wheel(cx.listener(|this: &mut Self, ev: &ScrollEvent, _w: &mut Window, cx: &mut Context<Self>| { this.zoom_scroll(ev, cx); }))
                            .when(self.history.is_empty(), |this| {
                                this.child(
                                    div()
                                        .py_6()
                                        .text_center()
                                        .text_sm()
                                        .text_color(muted)
                                        .child("暂无历史记录"),
                                )
                            })
                            .children(rows),
                    ),
            )
            .into_any_element()
    }
}
