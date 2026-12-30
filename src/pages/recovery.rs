use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::Input;
use gpui_kit::component::label::Label;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::select::Select;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, IconName, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{Estimate, FileunLockApp, LogLevel, RunStatus};
use crate::engine::charset::CUSTOM_CHARSET_INDEX;
use crate::engine::{format_count, format_duration, format_size, Mode};

impl FileunLockApp {
    pub(crate) fn render_recovery(&self, estimate: &Estimate, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .w_full()
            .gap_4()
            .px_5()
            .py_4()
            .child(self.render_left_column(estimate, cx))
            .child(self.render_right_column(cx))
            .into_any_element()
    }

    fn render_file_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let danger = theme.danger;
        let warning = theme.warning;

        let info: AnyElement = if self.analyzing {
            div()
                .text_xs()
                .text_color(muted)
                .child("正在分析文件，请稍候…")
                .into_any_element()
        } else if let Some(err) = &self.analysis_error {
            div()
                .text_xs()
                .text_color(danger)
                .child(err.clone())
                .into_any_element()
        } else if let Some(target) = &self.target {
            let status_tag = if target.encrypted {
                Tag::success().child("已加密")
            } else {
                Tag::warning().child("未加密")
            };
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(Tag::secondary().child(target.format.label()))
                .child(div().text_xs().text_color(muted).child(format_size(target.size)))
                .child(status_tag)
                .when(!target.encrypted, |this| {
                    this.child(div().text_xs().text_color(warning).child("无需恢复密码"))
                })
                .into_any_element()
        } else {
            div()
                .text_xs()
                .text_color(muted)
                .child("支持 ZIP / 7Z / RAR / PDF / Office 加密文档，可点击“浏览”或直接拖入文件")
                .into_any_element()
        };

        let resume_hint: AnyElement = if let Some(saved) = &self.resume {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .text_xs()
                .text_color(theme.success)
                .child(format!(
                    "发现未完成进度（{}），开始后将跳过前 {} 个候选",
                    saved.saved_at, saved.next_index
                ))
                .into_any_element()
        } else {
            div().into_any_element()
        };

        self.card(cx)
            .child(self.section_title(IconName::File, "目标文件", cx))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(Input::new(&self.file_input).w_full()))
                    .child(
                        Button::new("browse-file")
                            .icon(IconName::FolderOpen)
                            .label("浏览")
                            .on_click(cx.listener(
                                |this: &mut Self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
                                    this.choose_file(window, cx);
                                },
                            )),
                    ),
            )
            .child(info)
            .child(resume_hint)
            .into_any_element()
    }

    fn render_mode_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let muted_bg = theme.muted;
        let primary = theme.primary;
        let primary_fg = theme.primary_foreground;
        let muted_fg = theme.muted_foreground;
        let hover_bg = theme.secondary_hover;
        let fg = theme.foreground;
        let modes = [
            Mode::Brute,
            Mode::Dictionary,
            Mode::Mask,
            Mode::Ai,
            Mode::Hybrid,
            Mode::Gpu,
        ];

        div()
            .flex()
            .flex_col()
            .gap_1()
            .p_1()
            .rounded_md()
            .bg(muted_bg)
            .children(modes.chunks(3).map(|row| {
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .children(row.iter().map(|mode| {
                        let m = *mode;
                        let active = self.mode == m;
                        div()
                            .id(m.key())
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .h(px(30.))
                            .rounded_md()
                            .cursor_pointer()
                            .text_sm()
                            .font_weight(FontWeight(if active { 600. } else { 400. }))
                            .text_color(if active { primary_fg } else { muted_fg })
                            .when(active, |this| this.bg(primary).text_color(primary_fg))
                            .when(!active, |this| {
                                this.hover(move |style| style.bg(hover_bg).text_color(fg))
                            })
                            .on_click(cx.listener(
                                move |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                    this.set_mode(m, cx);
                                },
                            ))
                            .child(m.label())
                    }))
            }))
            .into_any_element()
    }

    fn render_charset_params(&self, hint: Option<&str>, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let custom = self.charset_index == CUSTOM_CHARSET_INDEX;
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .child(Label::new("最小长度").text_xs().text_color(muted))
                            .child(Input::new(&self.min_len_input).w_full()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .child(Label::new("最大长度").text_xs().text_color(muted))
                            .child(Input::new(&self.max_len_input).w_full()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(Label::new("字符集").text_xs().text_color(muted))
                    .child(Select::new(&self.charset_select).w_full()),
            )
            .when(custom, |this| {
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(Label::new("自定义字符").text_xs().text_color(muted))
                        .child(Input::new(&self.custom_charset_input).w_full().cleanable(true)),
                )
            })
            .when_some(hint.map(|s| s.to_string()), |this, hint| {
                this.child(div().text_xs().text_color(muted).child(hint))
            })
            .into_any_element()
    }

    fn render_dict_params(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        Label::new("字典文件（留空使用内置常用密码字典）")
                            .text_xs()
                            .text_color(muted),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&self.wordlist_input).w_full().cleanable(true)),
                            )
                            .child(
                                Button::new("browse-dict")
                                    .icon(IconName::FolderOpen)
                                    .label("选择")
                                    .on_click(cx.listener(
                                        |this: &mut Self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
                                            this.choose_wordlist(window, cx);
                                        },
                                    )),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        Switch::new("variants")
                            .checked(self.variants)
                            .on_click(cx.listener(
                                |this: &mut Self, checked: &bool, _w: &mut Window, cx: &mut Context<Self>| {
                                    this.variants = *checked;
                                    this.config.variants = *checked;
                                    this.config.save();
                                    cx.notify();
                                },
                            )),
                    )
                    .child(Label::new("扩展常见变体").text_sm()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child("变体会为每个词追加年份、常用后缀并尝试首字母大写，可显著提升命中率"),
            )
            .into_any_element()
    }

    fn render_mask_params(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(Label::new("掩码表达式").text_xs().text_color(muted))
                    .child(Input::new(&self.mask_input).w_full().cleanable(true)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child("?l 小写字母   ?u 大写字母   ?d 数字   ?s 符号   ?a 全部可打印字符   ?? 字面问号"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child("示例：?u?l?l?l?d?d?d?d 表示首字母大写、其余小写、末尾 4 位数字"),
            )
            .into_any_element()
    }

    fn render_gpu_status(&self, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (text, color) = match (&self.hashcat.exe, &self.gpu_name) {
            (Some(_), gpu) => (
                format!(
                    "Hashcat {} 已就绪 · {}",
                    self.hashcat.version.clone().unwrap_or_default(),
                    gpu.clone().unwrap_or_else(|| "GPU 可用".into())
                ),
                theme.success,
            ),
            (None, Some(g)) => (
                format!("{} · 未检测到 Hashcat：ZIP 使用内置 GPU 内核，其他格式回退 CPU", g),
                theme.warning,
            ),
            (None, None) => (
                "未检测到 Hashcat 与 NVIDIA 显卡，GPU 模式将回退 CPU".to_string(),
                theme.muted_foreground,
            ),
        };
        div()
            .flex()
            .flex_row()
            .items_start()
            .gap_2()
            .p_2()
            .rounded_md()
            .bg(theme.muted)
            .child(Icon::new(IconName::Cpu).with_size(px(14.)).text_color(color))
            .child(div().text_xs().text_color(color).child(text))
            .into_any_element()
    }

    fn render_gpu_params(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(self.render_gpu_status(cx))
            .child(self.render_charset_params(None, cx))
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child("GPU 模式通过 Hashcat 进行掩码/暴力破解（仅使用 GPU）；Hashcat 不可用时自动回退：ZIP 使用内置 wgpu GPU 内核，其余格式回退 CPU"),
            )
            .into_any_element()
    }

    fn render_hybrid_params(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(Label::new("第一阶段：字典（留空使用内置字典）").text_xs().text_color(muted))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&self.wordlist_input).w_full().cleanable(true)),
                            )
                            .child(
                                Button::new("browse-dict-hybrid")
                                    .icon(IconName::FolderOpen)
                                    .label("选择")
                                    .on_click(cx.listener(
                                        |this: &mut Self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
                                            this.choose_wordlist(window, cx);
                                        },
                                    )),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        Switch::new("variants-hybrid")
                            .checked(self.variants)
                            .on_click(cx.listener(
                                |this: &mut Self, checked: &bool, _w: &mut Window, cx: &mut Context<Self>| {
                                    this.variants = *checked;
                                    this.config.variants = *checked;
                                    this.config.save();
                                    cx.notify();
                                },
                            )),
                    )
                    .child(Label::new("扩展常见变体").text_sm()),
            )
            .child(Label::new("第二阶段：暴力枚举").text_xs().text_color(muted))
            .child(self.render_charset_params(None, cx))
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child("先尝试字典中的候选，再按字符集与长度范围枚举"),
            )
            .into_any_element()
    }

    fn render_mode_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let params: AnyElement = match self.mode {
            Mode::Brute => self.render_charset_params(None, cx),
            Mode::Dictionary => self.render_dict_params(cx),
            Mode::Mask => self.render_mask_params(cx),
            Mode::Ai => self.render_charset_params(
                Some("先尝试常用密码、年份、键盘序列与文件名变体，再按字符集顺序枚举"),
                cx,
            ),
            Mode::Hybrid => self.render_hybrid_params(cx),
            Mode::Gpu => self.render_gpu_params(cx),
        };
        self.card(cx)
            .child(self.section_title(IconName::Settings, "恢复方式", cx))
            .child(self.render_mode_tabs(cx))
            .child(params)
            .into_any_element()
    }

    fn render_estimate_card(&self, estimate: &Estimate, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let danger = cx.theme().danger;
        let primary = cx.theme().primary;
        let total_text = match estimate.total {
            Some(total) => format_count(total),
            None => "—".to_string(),
        };
        self.card(cx)
            .child(self.section_title(IconName::ChartPie, "空间预估", cx))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(Label::new("候选密码总数").text_sm().text_color(muted))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight(600.))
                            .text_color(primary)
                            .child(total_text),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(Label::new("密码空间规模").text_sm().text_color(muted))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight(600.))
                            .child(estimate.strength.to_string()),
                    ),
            )
            .when_some(estimate.hint.clone(), |this, hint| {
                this.child(div().text_xs().text_color(danger).child(hint))
            })
            .into_any_element()
    }

    fn render_controls(&self, cx: &mut Context<Self>) -> AnyElement {
        let running = self.task.is_some();
        let paused = self
            .task
            .as_ref()
            .map(|t| t.snapshot().paused)
            .unwrap_or(false);
        let can_start = !running
            && !self.analyzing
            && self
                .target
                .as_ref()
                .map(|t| t.encrypted)
                .unwrap_or(false);

        let start_label = if running {
            if paused { "继续恢复" } else { "暂停" }
        } else {
            "开始恢复"
        };
        let start_icon = if running {
            if paused { IconName::Play } else { IconName::Pause }
        } else {
            IconName::Play
        };
        let start_button = Button::new("start-task")
            .primary()
            .icon(start_icon)
            .label(start_label)
            .loading(self.analyzing)
            .disabled(!running && !can_start)
            .on_click(cx.listener(
                |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                    if this.task.is_some() {
                        this.toggle_pause(cx);
                    } else {
                        this.start_task(cx);
                    }
                },
            ));

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(div().flex_1().child(start_button.w_full()))
            .child(
                Button::new("stop-task")
                    .icon(IconName::Square)
                    .label("停止")
                    .disabled(!running)
                    .on_click(cx.listener(
                        |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                            this.stop_task(cx);
                        },
                    )),
            )
            .child(
                Button::new("classic-manager")
                    .ghost()
                    .icon(IconName::Settings2)
                    .tooltip("经典管理")
                    .on_click(cx.listener(
                        |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                            this.open_classic(cx);
                        },
                    )),
            )
            .into_any_element()
    }

    fn render_left_column(&self, estimate: &Estimate, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("left-column")
            .flex()
            .flex_col()
            .gap_3()
            .w(px(400.))
            .flex_shrink_0()
            .h_full()
            .overflow_y_scroll()
            .on_scroll_wheel(cx.listener(|this: &mut Self, ev: &ScrollEvent, _w: &mut Window, cx: &mut Context<Self>| { this.zoom_scroll(ev, cx); }))
            .child(self.render_file_card(cx))
            .child(self.render_mode_card(cx))
            .child(self.render_estimate_card(estimate, cx))
            .child(self.render_controls(cx))
            .into_any_element()
    }

    fn render_progress_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let success = theme.success;
        let danger = theme.danger;
        let warning = theme.warning;
        let secondary = theme.secondary;
        let pct = self.progress_percent();
        let status_color = match &self.status {
            RunStatus::Found => success,
            RunStatus::Error(_) => danger,
            RunStatus::Paused => warning,
            RunStatus::Exhausted => warning,
            _ => theme.foreground,
        };

        let mut card = self
            .card(cx)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(self.section_title(IconName::Info, "恢复进度", cx))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight(700.))
                            .text_color(if self.status == RunStatus::Found {
                                success
                            } else {
                                theme.foreground
                            })
                            .child(format!("{:.1}%", pct)),
                    ),
            )
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight(600.))
                    .text_color(status_color)
                    .child(self.status_title()),
            )
            .child(Progress::new("recovery-progress").value(pct).w_full())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_3()
                    .child(self.stat_block("已尝试", format_count(self.attempts as u128), cx))
                    .child(self.stat_block(
                        "速度",
                        if self.speed > 0.0 {
                            format!("{}/s", format_count(self.speed as u128))
                        } else {
                            "—".to_string()
                        },
                        cx,
                    ))
                    .child(self.stat_block(
                        "已用时间",
                        format_duration(self.elapsed_ms as f64 / 1000.0),
                        cx,
                    ))
                    .child(self.stat_block("预计剩余", self.eta_text(), cx)),
            );

        if let RunStatus::Error(msg) = &self.status {
            card = card.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(danger)
                    .child(
                        Icon::new(IconName::CircleAlert)
                            .with_size(px(16.))
                            .text_color(danger),
                    )
                    .child(div().text_sm().text_color(danger).child(msg.clone())),
            );
        }

        if let Some(password) = &self.result {
            let mut result_box = div()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(success)
                .bg(secondary)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            Icon::new(IconName::CircleCheck)
                                .with_size(px(16.))
                                .text_color(success),
                        )
                        .child(
                            Label::new("恢复成功，密码如下")
                                .text_sm()
                                .font_weight(FontWeight(600.))
                                .text_color(success),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xl()
                                .font_family("Consolas")
                                .font_weight(FontWeight(700.))
                                .child(password.clone()),
                        )
                        .child(
                            Button::new("copy-password")
                                .icon(IconName::Copy)
                                .label("复制密码")
                                .on_click(cx.listener(
                                    |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                        this.copy_password(cx);
                                    },
                                )),
                        ),
                );
            if let Some(analysis) = &self.result_analysis {
                result_box = result_box.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(format!(
                            "长度 {} · 估算熵值 {:.1} bits · 强度 {}",
                            analysis.length, analysis.entropy, analysis.level
                        )),
                );
            }
            result_box = result_box.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("export-result")
                            .ghost()
                            .small()
                            .icon(IconName::FileText)
                            .label("导出结果报告")
                            .on_click(cx.listener(
                                |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                    this.export_result_report();
                                    cx.notify();
                                },
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child("找到密码时已自动保存到 results 目录"),
                    ),
            );
            card = card.child(result_box);
        }

        card.into_any_element()
    }

    fn render_log_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let success = cx.theme().success;
        let warning = cx.theme().warning;
        let danger = cx.theme().danger;

        let lines = self.logs.iter().map(|line| {
            let color = match line.level {
                LogLevel::Info => fg,
                LogLevel::Success => success,
                LogLevel::Warn => warning,
                LogLevel::Error => danger,
            };
            div()
                .flex()
                .flex_row()
                .items_start()
                .gap_2()
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(muted)
                        .child(format!("[{}]", line.time)),
                )
                .child(div().text_color(color).child(line.text.clone()))
        });

        self.card(cx)
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(self.section_title(IconName::SquareTerminal, "运行日志", cx))
                    .child(
                        Button::new("clear-log")
                            .ghost()
                            .small()
                            .label("清空")
                            .on_click(cx.listener(
                                |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                    this.logs.clear();
                                    cx.notify();
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .id("log-scroll")
                    .flex()
                    .flex_col()
                    .gap_1()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.log_scroll)
                    .on_scroll_wheel(cx.listener(|this: &mut Self, ev: &ScrollEvent, _w: &mut Window, cx: &mut Context<Self>| { this.zoom_scroll(ev, cx); }))
                    .text_xs()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .when(self.logs.is_empty(), |this| {
                                this.child(div().text_color(muted).child("暂无日志"))
                            })
                            .children(lines),
                    ),
            )
            .into_any_element()
    }

    fn render_right_column(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(self.render_progress_card(cx))
            .child(self.render_ecg_card(cx))
            .child(self.render_log_card(cx))
            .into_any_element()
    }

    fn render_ecg_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let running = self.task.is_some();
        let color = if running { theme.success } else { theme.primary };
        let grid = theme.border;
        let phase = self.ecg_phase;
        let amp = if running { 1.0 } else { 0.7 };
        let status_text = if running { "监测中" } else { "待机" };

        self.card(cx)
            .flex_none()
            .gap_2()
            .py_3()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(self.section_title(IconName::Cpu, "系统波形 · ECG", cx))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .text_xs()
                            .text_color(color)
                            .child(div().size(px(6.)).rounded_full().bg(color))
                            .child(status_text),
                    ),
            )
            .child(
                canvas(
                    |_bounds, _window, _cx| {},
                    move |bounds, _state, window, _cx| {
                        let w = bounds.size.width.as_f32();
                        let h = bounds.size.height.as_f32();
                        let ox = bounds.origin.x.as_f32();
                        let oy = bounds.origin.y.as_f32();
                        let baseline = oy + h * 0.58;

                        let mut base = PathBuilder::stroke(px(1.0));
                        base.move_to(point(px(ox), px(baseline)));
                        base.line_to(point(px(ox + w), px(baseline)));
                        if let Ok(path) = base.build() {
                            window.paint_path(path, grid);
                        }

                        let cycles = 2.6f32;
                        let n = 260u32;
                        let mut pb = PathBuilder::stroke(px(2.0));
                        let mut started = false;
                        for i in 0..=n {
                            let t = i as f32 / n as f32;
                            let u = (t * cycles - phase * cycles * 1.6).rem_euclid(1.0);
                            let v = ecg_value(u);
                            let x = ox + t * w;
                            let y = baseline - v * h * 0.40 * amp;
                            let p = point(px(x), px(y));
                            if started {
                                pb.line_to(p);
                            } else {
                                pb.move_to(p);
                                started = true;
                            }
                        }
                        if let Ok(path) = pb.build() {
                            window.paint_path(path, color);
                        }
                    },
                )
                .w_full()
                .h(px(64.)),
            )
            .into_any_element()
    }
}

fn ecg_gauss(u: f32, c: f32, w: f32, a: f32) -> f32 {
    let d = (u - c) / w;
    a * (-d * d).exp()
}

/// One heartbeat cycle (P-QRS-T) sampled at u in 0..1.
fn ecg_value(u: f32) -> f32 {
    ecg_gauss(u, 0.16, 0.035, 0.12)
        + ecg_gauss(u, 0.265, 0.010, -0.14)
        + ecg_gauss(u, 0.29, 0.011, 1.0)
        + ecg_gauss(u, 0.315, 0.010, -0.28)
        + ecg_gauss(u, 0.48, 0.055, 0.24)
}
