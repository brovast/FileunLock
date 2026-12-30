use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::Input;
use gpui_kit::component::label::Label;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::select::Select;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, IconName, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::FileunLockApp;
use crate::engine::format_size;
use crate::tools;

const TOOL_TABS: [&str; 6] = ["Base64", "AES", "哈希", "系统信息", "进程管理", "磁盘分析"];

impl FileunLockApp {
    pub(crate) fn tool_b64(&mut self, encode: bool, cx: &mut Context<Self>) {
        let input = self.tool_input.read(cx).value().to_string();
        let result = if encode {
            Ok(tools::b64_encode(&input))
        } else {
            tools::b64_decode(&input)
        };
        match result {
            Ok(out) => {
                self.tool_output = out;
                self.log(crate::app::LogLevel::Info, format!("Base64 {}完成", if encode { "编码" } else { "解码" }));
            }
            Err(e) => {
                self.tool_output = format!("错误：{}", e);
            }
        }
        cx.notify();
    }

    pub(crate) fn tool_aes(&mut self, encrypt: bool, cx: &mut Context<Self>) {
        let input = self.tool_input.read(cx).value().to_string();
        let pass = self.tool_input2.read(cx).value().to_string();
        if pass.is_empty() {
            self.tool_output = "错误：请输入密码 / 口令".into();
            cx.notify();
            return;
        }
        let result = if encrypt {
            tools::aes_encrypt(&pass, &input)
        } else {
            tools::aes_decrypt(&pass, &input)
        };
        match result {
            Ok(out) => {
                self.tool_output = out;
                self.log(crate::app::LogLevel::Info, format!("AES-256-CBC {}完成", if encrypt { "加密" } else { "解密" }));
            }
            Err(e) => self.tool_output = format!("错误：{}", e),
        }
        cx.notify();
    }

    pub(crate) fn tool_hash(&mut self, cx: &mut Context<Self>) {
        let input = self.tool_input.read(cx).value().to_string();
        let alg = self
            .tool_alg
            .read(cx)
            .selected_value()
            .copied()
            .unwrap_or("SHA256")
            .to_string();
        match tools::hash_hex(&alg, &input) {
            Ok(out) => self.tool_output = format!("{}: {}", alg, out),
            Err(e) => self.tool_output = format!("错误：{}", e),
        }
        cx.notify();
    }

    fn render_tool_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let primary = theme.primary;
        let primary_fg = theme.primary_foreground;
        let muted_fg = theme.muted_foreground;
        let muted_bg = theme.muted;
        let hover_bg = theme.secondary_hover;
        let fg = theme.foreground;
        div()
            .flex()
            .flex_row()
            .gap_1()
            .p_1()
            .rounded_md()
            .bg(muted_bg)
            .children(TOOL_TABS.iter().enumerate().map(|(i, label)| {
                let active = self.tool_tab == i;
                div()
                    .id(("tool-tab", i))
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
                            this.tool_tab = i;
                            if i >= 3 {
                                this.refresh_tools_data();
                            }
                            cx.notify();
                        },
                    ))
                    .child(*label)
            }))
            .into_any_element()
    }

    fn render_tool_output(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        self.card(cx)
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(self.section_title(IconName::FileText, "输出", cx))
                    .when(!self.tool_output.is_empty(), |this| {
                        this.child(
                            Button::new("tool-copy")
                                .ghost()
                                .small()
                                .icon(IconName::Copy)
                                .label("复制")
                                .on_click(cx.listener(
                                    |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(this.tool_output.clone()));
                                    },
                                )),
                        )
                    }),
            )
            .child(
                div()
                    .id("tool-output")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .on_scroll_wheel(cx.listener(|this: &mut Self, ev: &ScrollEvent, _w: &mut Window, cx: &mut Context<Self>| { this.zoom_scroll(ev, cx); }))
                    .track_scroll(&self.tool_output_scroll)
                    .font_family("Consolas")
                    .text_sm()
                    .when(self.tool_output.is_empty(), |this| {
                        this.child(div().text_color(muted).child("结果会显示在这里"))
                    })
                    .child(self.tool_output.clone()),
            )
            .into_any_element()
    }

    pub(crate) fn render_tools_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let success = theme.success;
        let primary = theme.primary;
        let warning = theme.warning;

        let content: AnyElement = match self.tool_tab {
            0 => self
                .card(cx)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(Label::new("输入文本").text_xs().text_color(muted))
                        .child(Input::new(&self.tool_input).w_full().cleanable(true)),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(
                            Button::new("b64-encode")
                                .primary()
                                .label("Base64 编码")
                                .on_click(cx.listener(
                                    |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                        this.tool_b64(true, cx);
                                    },
                                )),
                        )
                        .child(
                            Button::new("b64-decode")
                                .label("Base64 解码")
                                .on_click(cx.listener(
                                    |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                        this.tool_b64(false, cx);
                                    },
                                )),
                        ),
                )
                .into_any_element(),
            1 => self
                .card(cx)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(Label::new("文本（加密时为明文，解密时为密文）").text_xs().text_color(muted))
                        .child(Input::new(&self.tool_input).w_full().cleanable(true)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(Label::new("密码 / 口令（SHA-256 派生密钥，随机 IV，PKCS#7 填充）").text_xs().text_color(muted))
                        .child(Input::new(&self.tool_input2).w_full().cleanable(true)),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(
                            Button::new("aes-encrypt")
                                .primary()
                                .label("AES-256 加密")
                                .on_click(cx.listener(
                                    |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                        this.tool_aes(true, cx);
                                    },
                                )),
                        )
                        .child(
                            Button::new("aes-decrypt")
                                .label("AES-256 解密")
                                .on_click(cx.listener(
                                    |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                        this.tool_aes(false, cx);
                                    },
                                )),
                        ),
                )
                .into_any_element(),
            2 => self
                .card(cx)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_end()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .w(px(140.))
                                .child(Label::new("算法").text_xs().text_color(muted))
                                .child(Select::new(&self.tool_alg).w_full()),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .flex_1()
                                .min_w_0()
                                .child(Label::new("输入文本").text_xs().text_color(muted))
                                .child(Input::new(&self.tool_input).w_full().cleanable(true)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(
                            Button::new("hash-compute")
                                .primary()
                                .label("计算哈希")
                                .on_click(cx.listener(
                                    |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                        this.tool_hash(cx);
                                    },
                                )),
                        ),
                )
                .into_any_element(),
            3 => self
                .card(cx)
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(self.section_title(IconName::Cpu, "系统信息", cx))
                        .child(
                            Button::new("sysinfo-refresh")
                                .ghost()
                                .small()
                                .icon(IconName::RefreshCw)
                                .label("刷新")
                                .on_click(cx.listener(
                                    |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                        this.sysinfo_text = tools::system_info_text();
                                        cx.notify();
                                    },
                                )),
                        ),
                )
                .child(
                    div()
                        .id("sysinfo")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .on_scroll_wheel(cx.listener(|this: &mut Self, ev: &ScrollEvent, _w: &mut Window, cx: &mut Context<Self>| { this.zoom_scroll(ev, cx); }))
                        .text_sm()
                        .child(self.sysinfo_text.clone()),
                )
                .into_any_element(),
            4 => {
                let rows = self.proc_rows.iter().map(|p| {
                    let pid = p.pid;
                    let selected = self.proc_selected == Some(pid);
                    div()
                        .id(("proc", pid as usize))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .cursor_pointer()
                        .bg(if selected { theme.secondary } else { theme.background })
                        .hover(move |s| s.bg(theme.secondary_hover))
                        .on_click(cx.listener(
                            move |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                this.proc_selected = Some(pid);
                                cx.notify();
                            },
                        ))
                        .child(div().w(px(70.)).text_xs().text_color(muted).child(format!("{}", p.pid)))
                        .child(div().flex_1().min_w_0().text_sm().child(p.name.clone()))
                        .child(div().text_xs().text_color(muted).child(format_size(p.memory)))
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
                            .child(self.section_title(IconName::Settings2, "进程管理", cx))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap_2()
                                    .child(
                                        Button::new("proc-refresh")
                                            .ghost()
                                            .small()
                                            .icon(IconName::RefreshCw)
                                            .label("刷新")
                                            .on_click(cx.listener(
                                                |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                                    this.proc_rows = tools::process_list();
                                                    cx.notify();
                                                },
                                            )),
                                    )
                                    .child(
                                        Button::new("proc-kill")
                                            .danger()
                                            .small()
                                            .label("结束选中进程")
                                            .disabled(self.proc_selected.is_none())
                                            .on_click(cx.listener(
                                                |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                                    if let Some(pid) = this.proc_selected {
                                                        let ok = tools::kill_process(pid);
                                                        this.log(
                                                            if ok { crate::app::LogLevel::Info } else { crate::app::LogLevel::Error },
                                                            format!("结束进程 {} {}", pid, if ok { "成功" } else { "失败" }),
                                                        );
                                                        this.proc_selected = None;
                                                        this.proc_rows = tools::process_list();
                                                        cx.notify();
                                                    }
                                                },
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("proc-list")
                            .flex()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .on_scroll_wheel(cx.listener(|this: &mut Self, ev: &ScrollEvent, _w: &mut Window, cx: &mut Context<Self>| { this.zoom_scroll(ev, cx); }))
                            .children(rows),
                    )
                    .into_any_element()
            }
            _ => {
                let rows = self.disk_rows.iter().map(|d| {
                    let used = d.total.saturating_sub(d.free);
                    let pct = if d.total > 0 {
                        used as f32 / d.total as f32 * 100.0
                    } else {
                        0.0
                    };
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_3()
                        .rounded_md()
                        .border_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight(600.))
                                        .child(format!("{}（{}）", d.name, d.mount)),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(muted)
                                        .child(format!(
                                            "已用 {} / 共 {} · 可用 {}",
                                            format_size(used),
                                            format_size(d.total),
                                            format_size(d.free)
                                        )),
                                ),
                        )
                        .child(Progress::new(SharedString::from(format!("disk-progress-{}", d.mount))).value(pct).w_full())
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
                            .child(self.section_title(IconName::HardDrive, "磁盘分析", cx))
                            .child(
                                Button::new("disk-refresh")
                                    .ghost()
                                    .small()
                                    .icon(IconName::RefreshCw)
                                    .label("刷新")
                                    .on_click(cx.listener(
                                        |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                            this.disk_rows = tools::disk_list();
                                            cx.notify();
                                        },
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .id("disk-list")
                            .flex()
                            .flex_col()
                            .gap_2()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .on_scroll_wheel(cx.listener(|this: &mut Self, ev: &ScrollEvent, _w: &mut Window, cx: &mut Context<Self>| { this.zoom_scroll(ev, cx); }))
                            .children(rows),
                    )
                    .into_any_element()
            }
        };

        let show_output = self.tool_tab <= 2;
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_4()
            .p_5()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        Label::new("工具箱")
                            .text_xl()
                            .font_weight(FontWeight(700.)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .text_xs()
                            .text_color(muted)
                            .child(Icon::new(IconName::Info).with_size(px(12.)))
                            .child("所有计算均在本机完成"),
                    ),
            )
            .child(self.render_tool_tabs(cx))
            .child(content)
            .when(show_output, |this| this.child(self.render_tool_output(cx)))
            .into_any_element()
    }
}
