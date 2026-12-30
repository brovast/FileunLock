use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::Input;
use gpui_kit::component::label::Label;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Icon, IconName, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{FileunLockApp, LogLevel};
use crate::engine::hashcat;
use crate::voice;

impl FileunLockApp {
    pub(crate) fn settings_save_voice(&mut self, cx: &mut Context<Self>) {
        self.config.voice_success = self.voice_success_input.read(cx).value().to_string();
        self.config.voice_fail = self.voice_fail_input.read(cx).value().to_string();
        self.config.music_success = self.music_success_input.read(cx).value().to_string();
        self.config.music_fail = self.music_fail_input.read(cx).value().to_string();
        self.config.save();
        self.log(LogLevel::Info, "语音播报设置已保存".to_string());
        cx.notify();
    }

    pub(crate) fn settings_save_personal(&mut self, cx: &mut Context<Self>) {
        self.config.author = self.author_input.read(cx).value().to_string();
        self.config.slogan = self.slogan_input.read(cx).value().to_string();
        self.config.qq = self.qq_input.read(cx).value().to_string();
        self.config.save();
        self.log(LogLevel::Info, "个性化设置已保存".to_string());
        cx.notify();
    }

    pub(crate) fn render_settings_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let primary = theme.primary;
        let primary_fg = theme.primary_foreground;
        let hover_bg = theme.secondary_hover;

        // Appearance
        let scales: [(f32, &str); 4] = [(0.9, "小"), (1.0, "标准"), (1.1, "大"), (1.2, "特大")];
        let appearance = self
            .card(cx)
            .child(self.section_title(IconName::Palette, "外观", cx))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(Label::new("深色模式").text_sm())
                            .child(div().text_xs().text_color(muted).child("在深色与浅色界面之间切换（Ctrl+T）")),
                    )
                    .child(
                        Switch::new("settings-dark")
                            .checked(self.dark)
                            .on_click(cx.listener(
                                |this: &mut Self, _checked: &bool, _w: &mut Window, cx: &mut Context<Self>| {
                                    this.toggle_theme(cx);
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(Label::new("界面缩放").text_sm())
                            .child(div().text_xs().text_color(muted).child("调整文字与控件的整体大小；也可随时按住 Ctrl 滚动鼠标滚轮连续缩放（75% – 150%）")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1()
                            .children(scales.into_iter().map(|(scale, label)| {
                                let active = (self.config.font_scale - scale).abs() < 0.01;
                                div()
                                    .id(SharedString::from(format!("scale-{}", label)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .h(px(28.))
                                    .px_3()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .text_xs()
                                    .text_color(if active { primary_fg } else { muted })
                                    .when(active, |this| this.bg(primary).text_color(primary_fg))
                                    .when(!active, |this| {
                                        this.hover(move |style| style.bg(hover_bg))
                                    })
                                    .on_click(cx.listener(
                                        move |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                            this.config.font_scale = scale;
                                            this.config.save();
                                            cx.notify();
                                        },
                                    ))
                                    .child(label)
                            })),
                    ),
            );

        // Personalization
        let personal = self
            .card(cx)
            .child(self.section_title(IconName::User, "个性化", cx))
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
                            .child(Label::new("作者名称").text_xs().text_color(muted))
                            .child(Input::new(&self.author_input).w_full()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .child(Label::new("QQ / 联系方式").text_xs().text_color(muted))
                            .child(Input::new(&self.qq_input).w_full()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(Label::new("标语").text_xs().text_color(muted))
                    .child(Input::new(&self.slogan_input).w_full()),
            )
            .child(
                Button::new("save-personal")
                    .primary()
                    .label("保存个性化设置")
                    .on_click(cx.listener(
                        |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                            this.settings_save_personal(cx);
                        },
                    )),
            );

        // Voice
        let voice_enabled = self.config.voice_enabled;
        let voice = self
            .card(cx)
            .child(self.section_title(IconName::Mic, "语音播报", cx))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(Label::new("启用语音与音乐提示").text_sm())
                            .child(div().text_xs().text_color(muted).child("恢复成功或失败时播报自定义文本，并可播放音乐文件")),
                    )
                    .child(
                        Switch::new("settings-voice")
                            .checked(voice_enabled)
                            .on_click(cx.listener(
                                |this: &mut Self, checked: &bool, _w: &mut Window, cx: &mut Context<Self>| {
                                    this.config.voice_enabled = *checked;
                                    this.config.save();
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
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .child(Label::new("成功播报文本").text_xs().text_color(muted))
                            .child(Input::new(&self.voice_success_input).w_full()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .child(Label::new("失败播报文本").text_xs().text_color(muted))
                            .child(Input::new(&self.voice_fail_input).w_full()),
                    ),
            )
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
                            .child(Label::new("成功音乐文件（可选）").text_xs().text_color(muted))
                            .child(Input::new(&self.music_success_input).w_full().cleanable(true)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .child(Label::new("失败音乐文件（可选）").text_xs().text_color(muted))
                            .child(Input::new(&self.music_fail_input).w_full().cleanable(true)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(
                        Button::new("save-voice")
                            .primary()
                            .label("保存语音设置")
                            .on_click(cx.listener(
                                |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                    this.settings_save_voice(cx);
                                },
                            )),
                    )
                    .child(
                        Button::new("test-voice")
                            .icon(IconName::Play)
                            .label("试听")
                            .on_click(cx.listener(
                                |this: &mut Self, _: &ClickEvent, _w: &mut Window, _cx: &mut Context<Self>| {
                                    let text = this.voice_success_input.read(_cx).value().to_string();
                                    std::thread::spawn(move || voice::speak(&text));
                                },
                            )),
                    ),
            );

        // GPU
        let gpu_text = match (&self.gpu_name, &self.hashcat.exe) {
            (gpu, Some(exe)) => format!(
                "{} · Hashcat {} · {}",
                gpu.clone().unwrap_or_else(|| "GPU 可用".into()),
                self.hashcat.version.clone().unwrap_or_default(),
                exe.display()
            ),
            (Some(gpu), None) => format!(
                "{} · 未检测到 Hashcat（ZIP 使用内置 wgpu GPU 内核，其他格式回退 CPU）",
                gpu
            ),
            (None, None) => "未检测到 NVIDIA 显卡与 Hashcat，GPU 模式将回退 CPU".to_string(),
        };
        let gpu = self
            .card(cx)
            .child(self.section_title(IconName::Cpu, "GPU 与 Hashcat", cx))
            .child(div().text_xs().text_color(muted).child(gpu_text))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(
                        Button::new("gpu-redetect")
                            .icon(IconName::RefreshCw)
                            .label("重新检测")
                            .on_click(cx.listener(
                                |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                    this.hashcat = hashcat::detect();
                                    this.gpu_name = hashcat::gpu_name();
                                    this.log(LogLevel::Info, "已重新检测 GPU 与 Hashcat".to_string());
                                    cx.notify();
                                },
                            )),
                    )
                    .child(
                        Button::new("gpu-diagnostics")
                            .label("导出 GPU 诊断")
                            .on_click(cx.listener(
                                |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                    this.export_gpu_diagnostics(cx);
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child("Hashcat 下载：https://hashcat.net/hashcat/ —— 解压后把 hashcat.exe 放到程序目录、hashcat-7.1.2 子目录或系统 PATH 即可自动识别"),
            );

        // Tray & shortcuts
        let misc = self
            .card(cx)
            .child(self.section_title(IconName::Info, "托盘与快捷键", cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .text_xs()
                    .text_color(muted)
                    .child("系统托盘：窗口关闭后程序仍驻留托盘，右键托盘图标可“显示主窗口”或“退出 FileunLock”，双击图标也可恢复窗口")
                    .child("Ctrl+O 选择文件 · Ctrl+T 切换主题 · Ctrl+Enter 开始/暂停 · Ctrl+1~6 切换页面"),
            );

        div()
            .id("settings-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_4()
            .p_5()
            .overflow_y_scroll()
            .on_scroll_wheel(cx.listener(|this: &mut Self, ev: &ScrollEvent, _w: &mut Window, cx: &mut Context<Self>| { this.zoom_scroll(ev, cx); }))
            .child(
                Label::new("设置")
                    .text_xl()
                    .font_weight(FontWeight(700.)),
            )
            .child(appearance)
            .child(personal)
            .child(voice)
            .child(gpu)
            .child(misc)
            .into_any_element()
    }
}
