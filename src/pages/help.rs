use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::label::Label;
use gpui_kit::component::{ActiveTheme, Icon, IconName, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::FileunLockApp;

const HELP_TABS: [&str; 4] = ["公告", "使用文档", "新手引导", "关于"];

const NOTICE: &[&str] = &[
    "使用公告",
    "",
    "1. 本工具仅用于恢复你本人拥有，或已获得明确授权的文件。",
    "2. 不得用于未经授权访问他人文件、规避技术措施、侵犯个人信息或商业秘密等任何违法活动。",
    "3. 所有计算都在本机完成，文件与密码不会离开你的磁盘，也不会被上传。",
    "4. 恢复出的密码、报告与日志属于敏感信息，请妥善保管并在任务完成后按需删除。",
    "5. 工具按“现状”提供，不保证一定恢复成功；密码空间可能远超可接受的计算时间。",
    "6. 使用本工具即表示你已理解并同意自行承担由此产生的全部责任。",
];

const DOCS: &[&str] = &[
    "使用文档",
    "",
    "【支持的格式】",
    "ZIP（ZipCrypto、WinZip AES-128/192/256）、7Z（AES-256）、RAR（RAR4 / RAR5）、PDF、Office（docx / xlsx / pptx / doc / ppt）。",
    "选择文件后程序会自动识别格式并探测是否加密；未加密的文件无需恢复。",
    "",
    "【六种恢复方式】",
    "· 暴力破解：按字符集与长度范围枚举所有组合，最通用。",
    "· 字典破解：使用内置常用密码字典或外部字典（每行一个密码），可叠加年份/后缀/首字母大写变体。",
    "· 掩码破解：按位指定字符类型，例如 ?u?l?l?l?d?d?d?d。",
    "· AI 智能：先尝试常用密码、年份、键盘序列与文件名变体，再按字符集顺序枚举。",
    "· 混合破解：先字典，后暴力。",
    "· GPU 加速：通过 Hashcat 调用显卡；未安装 Hashcat 时，ZIP 自动使用内置 wgpu GPU 内核，其余格式回退 CPU。",
    "",
    "【掩码语法】",
    "?l 小写字母  ?u 大写字母  ?d 数字  ?s 符号  ?a 全部可打印 ASCII 字符  ?? 字面问号；其它字符按字面固定。",
    "",
    "【GPU 与 Hashcat】",
    "Hashcat 官方下载：https://hashcat.net/hashcat/",
    "解压后把 hashcat.exe 放在程序同目录、hashcat-7.1.2 子目录、bin/tools 子目录、系统 PATH 或 C:\\Program Files\\hashcat\\ 即可自动识别。",
    "内置 wgpu 内核仅覆盖 ZIP（ZipCrypto 与 WinZip AES），命中候选会再经过本地验证器复核，保证结果正确。",
    "",
    "【断点续跑】",
    "CPU 任务运行期间每秒自动保存进度（%APPDATA%\\FileUnLock\\progress.json）；再次选择同一文件时会自动恢复参数，并从上次位置继续。",
    "停止任务不会丢失进度；找到密码或穷举完毕后进度自动清除。",
    "",
    "【批量队列】",
    "在“批量队列”页添加多个文件，按当前“恢复”页选择的模式与参数依次处理；队列自动保存到 batch_queue.json。",
    "",
    "【结果与统计】",
    "找到密码时会自动生成结果报告：%APPDATA%\\FileUnLock\\results\\<文件名>_cracked.txt，包含文件信息、密码、长度、熵值、尝试次数与耗时。",
    "“统计”页记录最近 100 条恢复历史（文件、格式、模式、结果、尝试次数、耗时）。",
    "",
    "【工具箱】",
    "Base64 编解码、AES-256-CBC 加解密（SHA-256 派生密钥 + 随机 IV）、MD5/SHA1/SHA256/SHA512 哈希、系统信息、进程管理、磁盘分析。",
    "",
    "【小提示】",
    "先缩小范围：知道大概长度、字符集或前缀时，优先用掩码或较窄的字符集。",
    "长度每增加一位，组合数会乘以字符集大小，请谨慎设置最大长度。",
];

const GUIDE: &[&str] = &[
    "新手引导",
    "",
    "第 1 步：选择文件",
    "点击“恢复”页的“浏览”，或把加密文件直接拖入窗口。程序会自动识别 ZIP / 7Z / RAR / PDF / Office 并显示加密状态。",
    "",
    "第 2 步：选择恢复方式",
    "· 只记得大概：先用“字典破解”或“AI 智能”。",
    "· 知道长度和字符范围：用“暴力破解”，或勾选“GPU 加速”。",
    "· 记得密码形状（如姓名拼音+年份）：用“掩码破解”。",
    "· 不确定：用“混合破解”，先字典后暴力。",
    "",
    "第 3 步：调整参数并查看预估",
    "在“空间预估”中确认候选总数与规模；候选数越大耗时越长。",
    "",
    "第 4 步：开始恢复",
    "点击“开始恢复”。运行中可随时暂停/继续或停止；CPU 任务会自动保存断点，下次选择同一文件可继续。",
    "",
    "第 5 步：获取结果",
    "成功后密码会显示在“恢复进度”卡片中，可一键复制；结果报告自动保存到 results 目录。",
    "",
    "第 6 步：更多功能",
    "多个文件请用“批量队列”；统计、Base64/AES/哈希、系统信息、进程与磁盘分析在“工具箱”；主题、语音播报与个性化在“设置”。",
];

impl FileunLockApp {
    pub(crate) fn render_help_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let primary = theme.primary;
        let primary_fg = theme.primary_foreground;
        let muted_bg = theme.muted;
        let hover_bg = theme.secondary_hover;
        let fg = theme.foreground;

        let tabs = div()
            .flex()
            .flex_row()
            .gap_1()
            .p_1()
            .rounded_md()
            .bg(muted_bg)
            .children(HELP_TABS.iter().enumerate().map(|(i, label)| {
                let active = self.help_tab == i;
                div()
                    .id(("help-tab", i))
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(30.))
                    .rounded_md()
                    .cursor_pointer()
                    .text_sm()
                    .font_weight(FontWeight(if active { 600. } else { 400. }))
                    .text_color(if active { primary_fg } else { muted })
                    .when(active, |this| this.bg(primary).text_color(primary_fg))
                    .when(!active, |this| {
                        this.hover(move |style| style.bg(hover_bg).text_color(fg))
                    })
                    .on_click(cx.listener(
                        move |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                            this.help_tab = i;
                            cx.notify();
                        },
                    ))
                    .child(*label)
            }));

        let body: AnyElement = match self.help_tab {
            0 => render_lines(NOTICE, muted),
            1 => render_lines(DOCS, muted),
            2 => render_lines(GUIDE, muted),
            _ => {
                let author = self.config.author.clone();
                let slogan = self.config.slogan.clone();
                let qq = self.config.qq.clone();
                let lines = vec![
                    "FileunLock v1.0.0".to_string(),
                    String::new(),
                    "简洁、专注的压缩包与文档密码恢复工具".to_string(),
                    "所有计算在本机完成，文件不会离开你的磁盘".to_string(),
                    String::new(),
                    format!("作者：{}", author),
                    format!("标语：{}", slogan),
                    if qq.trim().is_empty() {
                        "联系方式：未填写（可在设置页填写）".to_string()
                    } else {
                        format!("联系方式：QQ {}", qq)
                    },
                    String::new(),
                    "技术栈：Rust · GPUI Kit · wgpu · Hashcat（可选）".to_string(),
                    "支持格式：ZIP / 7Z / RAR / PDF / Office".to_string(),
                    "恢复模式：暴力 / 字典 / 掩码 / AI 智能 / 混合 / GPU 加速".to_string(),
                    "开源许可：MIT License".to_string(),
                ];
                let text = lines.join("\n");
                div()
                    .id("about-body")
                    .flex()
                    .flex_col()
                    .gap_2()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        Label::new("FileunLock")
                            .text_xl()
                            .font_weight(FontWeight(700.)),
                    )
                    .child(div().text_sm().text_color(muted).child(text))
                    .into_any_element()
            }
        };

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
                        Label::new("帮助")
                            .text_xl()
                            .font_weight(FontWeight(700.)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(
                                Button::new("open-guide")
                                    .icon(IconName::Info)
                                    .label("打开新手引导弹窗")
                                    .on_click(cx.listener(
                                        |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                            this.open_guide(cx);
                                        },
                                    )),
                            )
                            .child(
                                Button::new("open-classic")
                                    .ghost()
                                    .icon(IconName::Settings2)
                                    .label("经典管理")
                                    .on_click(cx.listener(
                                        |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                                            this.open_classic(cx);
                                        },
                                    )),
                            ),
                    ),
            )
            .child(tabs)
            .child(
                self.card(cx)
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("help-body")
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .on_scroll_wheel(cx.listener(|this: &mut Self, ev: &ScrollEvent, _w: &mut Window, cx: &mut Context<Self>| { this.zoom_scroll(ev, cx); }))
                            .child(body),
                    ),
            )
            .into_any_element()
    }
}

fn render_lines(lines: &[&str], muted: Hsla) -> AnyElement {
    div()
        .id("help-lines")
        .flex()
        .flex_col()
        .gap_2()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .children(lines.iter().enumerate().map(|(i, line)| {
            let is_title = i == 0;
            let is_section = line.starts_with('【') || line.starts_with("第 ");
            let text = if line.is_empty() { " ".to_string() } else { line.to_string() };
            div()
                .text_sm()
                .when(is_title, |this| this.text_xl().font_weight(FontWeight(700.)))
                .when(is_section, |this| this.font_weight(FontWeight(600.)))
                .when(!is_title && !is_section, |this| this.text_color(muted))
                .child(text)
        }))
        .into_any_element()
}
