use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::label::Label;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, IconName, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{FileunLockApp, LogLevel, Page};
use crate::engine::{format_count, format_duration};

pub(crate) const GUIDE_STEPS: [(&str, &str, IconName); 5] = [
    (
        "选择加密文件",
        "点击「浏览」选择文件，或把文件直接拖入窗口。支持 ZIP、7Z、RAR、PDF 与 Office 文档，程序会自动识别格式并确认是否加密。",
        IconName::File,
    ),
    (
        "选择恢复方式",
        "只记得大概：先用「字典破解」或「AI 智能」；知道长度和字符范围：用「暴力破解」或「GPU 加速」；记得密码形状（如姓名拼音 + 年份）：用「掩码破解」。",
        IconName::Settings2,
    ),
    (
        "调整参数，查看预估",
        "设置长度范围、字符集或字典（可叠加年份 / 后缀 / 首字母大写变体）。左侧「空间预估」显示候选总数与规模，先缩小范围能大幅缩短时间。",
        IconName::Search,
    ),
    (
        "开始恢复",
        "点击「开始恢复」，运行中可随时暂停 / 继续 / 停止。CPU 任务每秒自动保存断点，再次选择同一文件会从断点继续；右侧 ECG 波形面板实时反映任务状态。",
        IconName::Play,
    ),
    (
        "获取结果",
        "成功后密码显示在「恢复进度」卡片中，可一键复制；结果报告自动保存到 results 目录，并在「统计」页留下记录。多个文件请使用「批量队列」。",
        IconName::CircleCheck,
    ),
];

impl FileunLockApp {
    pub(crate) fn render_overlays(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.guide_open {
            self.render_guide_modal(cx)
        } else if self.classic_open {
            self.render_classic_modal(cx)
        } else {
            div().into_any_element()
        }
    }

    fn modal_backdrop(&self, cx: &mut Context<Self>) -> Div {
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(cx.theme().overlay)
    }

    fn render_guide_modal(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let primary = theme.primary;
        let primary_fg = theme.primary_foreground;
        let border = theme.border;
        let total = GUIDE_STEPS.len();
        let step = self.guide_step.min(total - 1);
        let (title, desc, icon) = &GUIDE_STEPS[step];

        let dots = (0..total).map(|i| {
            let active = i == step;
            div()
                .size(px(if active { 8. } else { 6. }))
                .rounded_full()
                .bg(if active { primary } else { border })
        });

        self.modal_backdrop(cx).child(
            div()
                .w(px(580.))
                .rounded_xl()
                .bg(theme.background)
                .border_1()
                .border_color(border)
                .shadow_xl()
                .p_6()
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(Icon::new(IconName::Info).with_size(px(16.)).text_color(primary))
                                .child(Label::new("新手引导").text_lg().font_weight(FontWeight(700.))),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_3()
                                .child(div().text_xs().text_color(muted).child(format!("{} / {}", step + 1, total)))
                                .child(
                                    Button::new("guide-close")
                                        .ghost()
                                        .small()
                                        .icon(IconName::Close)
                                        .on_click(cx.listener(
                                            |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                                this.close_guide(cx);
                                            },
                                        )),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap_4()
                        .child(
                            div()
                                .size(px(56.))
                                .flex_none()
                                .rounded_full()
                                .bg(theme.secondary)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(Icon::new(icon.clone()).with_size(px(26.)).text_color(primary)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .flex_1()
                                .min_w_0()
                                .child(Label::new(*title).text_xl().font_weight(FontWeight(700.)))
                                .child(div().text_sm().text_color(muted).child(*desc)),
                        ),
                )
                .child(div().flex().flex_row().items_center().gap_1().children(dots))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            Button::new("guide-skip")
                                .ghost()
                                .label("跳过引导")
                                .on_click(cx.listener(
                                    |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                        this.close_guide(cx);
                                    },
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap_2()
                                .child(
                                    Button::new("guide-prev")
                                        .label("上一步")
                                        .disabled(step == 0)
                                        .on_click(cx.listener(
                                            |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                                this.guide_prev(cx);
                                            },
                                        )),
                                )
                                .child(
                                    Button::new("guide-next")
                                        .primary()
                                        .label(if step + 1 >= total { "完成" } else { "下一步" })
                                        .on_click(cx.listener(
                                            |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                                this.guide_next(cx);
                                            },
                                        )),
                                ),
                        ),
                ),
        )
        .into_any_element()
    }

    fn render_classic_modal(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let border = theme.border;
        let primary = theme.primary;
        let success = theme.success;
        let danger = theme.danger;
        let warning = theme.warning;

        let (status_text, status_color) = match &self.status {
            crate::app::RunStatus::Found => ("已找到密码", success),
            crate::app::RunStatus::Error(_) => ("任务出错", danger),
            crate::app::RunStatus::Paused => ("已暂停", warning),
            crate::app::RunStatus::Exhausted => ("已穷举完毕", warning),
            crate::app::RunStatus::Stopped => ("已停止", warning),
            crate::app::RunStatus::Running => ("运行中", success),
            crate::app::RunStatus::Idle => ("空闲", muted),
        };
        let file_name = self
            .target
            .as_ref()
            .map(|t| {
                std::path::Path::new(&t.path)
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| t.path.display().to_string())
            })
            .unwrap_or_else(|| "未选择文件".to_string());
        let pct = self.progress_percent();
        let info_rows: Vec<(&str, String)> = vec![
            ("当前文件", file_name),
            ("恢复模式", self.mode.label().to_string()),
            ("任务状态", status_text.to_string()),
            ("进度", format!("{:.1}%", pct)),
            ("已尝试", format_count(self.attempts as u128)),
            (
                "速度",
                if self.speed > 0.0 {
                    format!("{}/s", format_count(self.speed as u128))
                } else {
                    "—".to_string()
                },
            ),
            ("已用时间", format_duration(self.elapsed_ms as f64 / 1000.0)),
            (
                "恢复结果",
                self.result
                    .clone()
                    .unwrap_or_else(|| "尚未找到".to_string()),
            ),
        ];
        let info = info_rows.into_iter().map(|(k, v)| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
                .child(div().text_xs().text_color(muted).child(k))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight(600.))
                        .text_color(if k == "任务状态" { status_color } else { theme.foreground })
                        .child(v),
                )
        });

        let queued = self.batch_items.len();
        let recent = self.history.iter().take(3).map(|r| {
            let color = if r.success { success } else { muted };
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .text_xs()
                .child(div().text_color(muted).child(r.time.clone()))
                .child(div().flex_1().min_w_0().text_color(color).child(r.file.clone()))
                .child(
                    div()
                        .text_color(if r.success { success } else { muted })
                        .child(if r.success {
                            r.password.clone().unwrap_or_default()
                        } else {
                            "未找到".to_string()
                        }),
                )
        });

        self.modal_backdrop(cx).child(
            div()
                .w(px(620.))
                .rounded_xl()
                .bg(theme.background)
                .border_1()
                .border_color(border)
                .shadow_xl()
                .p_6()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(Icon::new(IconName::Settings2).with_size(px(16.)).text_color(primary))
                                .child(Label::new("经典管理").text_lg().font_weight(FontWeight(700.))),
                        )
                        .child(
                            Button::new("classic-close")
                                .ghost()
                                .small()
                                .icon(IconName::Close)
                                .on_click(cx.listener(
                                    |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                        this.close_classic(cx);
                                    },
                                )),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child("统一管理当前任务、断点进度、结果与队列；这里的操作与主界面完全等价。"),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_3()
                        .rounded_lg()
                        .bg(theme.muted)
                        .children(info),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            Button::new("classic-save")
                                .icon(IconName::Copy)
                                .label("保存进度")
                                .on_click(cx.listener(
                                    |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                        this.save_progress_now(cx);
                                    },
                                )),
                        )
                        .child(
                            Button::new("classic-load")
                                .icon(IconName::Play)
                                .label("恢复上次进度")
                                .on_click(cx.listener(
                                    |this: &mut Self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
                                        this.load_progress_now(window, cx);
                                    },
                                )),
                        )
                        .child(
                            Button::new("classic-clear")
                                .label("清除进度")
                                .on_click(cx.listener(
                                    |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                        this.clear_progress_now(cx);
                                    },
                                )),
                        )
                        .child(
                            Button::new("classic-export")
                                .label("导出结果报告")
                                .disabled(self.result.is_none())
                                .on_click(cx.listener(
                                    |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                        if let Some(path) = this.export_result_report() {
                                            this.log(
                                                LogLevel::Success,
                                                format!("结果报告已保存：{}", path.display()),
                                            );
                                            cx.notify();
                                        }
                                    },
                                )),
                        )
                        .child(
                            Button::new("classic-copy")
                                .primary()
                                .label("复制密码")
                                .disabled(self.result.is_none())
                                .on_click(cx.listener(
                                    |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                        this.copy_password(cx);
                                        cx.notify();
                                    },
                                )),
                        ),
                )
                .child(div().h(px(1.)).w_full().bg(border))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(format!("批量队列：{} 个文件 · 历史记录：{} 条", queued, self.history.len())),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap_2()
                                .child(
                                    Button::new("classic-go-batch")
                                        .ghost()
                                        .small()
                                        .label("前往批量队列")
                                        .on_click(cx.listener(
                                            |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                                this.classic_open = false;
                                                this.set_page(Page::Batch, cx);
                                            },
                                        )),
                                )
                                .child(
                                    Button::new("classic-go-stats")
                                        .ghost()
                                        .small()
                                        .label("查看统计")
                                        .on_click(cx.listener(
                                            |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                                this.classic_open = false;
                                                this.set_page(Page::Stats, cx);
                                            },
                                        )),
                                ),
                        ),
                )
                .when(self.history.is_empty(), |this| {
                    this.child(div().text_xs().text_color(muted).child("暂无历史记录"))
                })
                .when(!self.history.is_empty(), |this| {
                    this.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(div().text_xs().text_color(muted).child("最近记录"))
                            .children(recent),
                    )
                })
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child("断点位置：%APPDATA%\\FileunLock\\progress.json · Ctrl+滚轮可连续缩放界面"),
                ),
        )
        .into_any_element()
    }
}
