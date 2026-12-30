use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::label::Label;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{
    ActiveTheme, Disableable, Icon, IconName, IndexPath, Sizable, Theme, ThemeMode,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::batch::{self, BatchEvent};
use crate::config::AppConfig;
use crate::engine::builtin;
use crate::engine::charset::{dedup_chars, preset_chars, CHARSET_LABELS, CUSTOM_CHARSET_INDEX};
use crate::engine::generator::pow_sat;
use crate::engine::hashcat;
use crate::engine::mask::parse_mask;
use crate::engine::progress::{self, SavedProgress};
use crate::engine::{
    format_count, format_duration, format_size, plan, Format, Mode, Outcome, ProbeResult,
    RunningTask, TaskPlan, TaskRequest, Verifier,
};
use crate::stats::{self, CrackRecord};
use crate::tools::{self, DiskRow, ProcRow};
use crate::voice;

gpui_kit::actions!(
    fileunlock,
    [
        OpenFile,
        ToggleTheme,
        StartPause,
        StopTask,
        ShowRecovery,
        ShowBatch,
        ShowStats,
        ShowTools,
        ShowSettings,
        ShowHelp
    ]
);

#[derive(Clone)]
pub(crate) struct TargetInfo {
    pub(crate) path: PathBuf,
    pub(crate) format: Format,
    pub(crate) size: u64,
    pub(crate) encrypted: bool,
}

#[derive(Clone, PartialEq)]
pub(crate) enum RunStatus {
    Idle,
    Running,
    Paused,
    Found,
    Exhausted,
    Stopped,
    Error(String),
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum LogLevel {
    Info,
    Success,
    Warn,
    Error,
}

pub(crate) struct LogLine {
    pub(crate) time: String,
    pub(crate) level: LogLevel,
    pub(crate) text: String,
}

pub(crate) struct Estimate {
    pub(crate) total: Option<u128>,
    pub(crate) strength: &'static str,
    pub(crate) hint: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Recovery,
    Batch,
    Stats,
    Tools,
    Settings,
    Help,
}

pub(crate) struct PasswordAnalysis {
    pub(crate) length: usize,
    pub(crate) entropy: f64,
    pub(crate) level: &'static str,
}

pub(crate) fn analyze_password(pw: &str) -> PasswordAnalysis {
    let len = pw.chars().count();
    let mut pool = 0u32;
    if pw.chars().any(|c| c.is_ascii_lowercase()) {
        pool += 26;
    }
    if pw.chars().any(|c| c.is_ascii_uppercase()) {
        pool += 26;
    }
    if pw.chars().any(|c| c.is_ascii_digit()) {
        pool += 10;
    }
    if pw.chars().any(|c| !c.is_ascii_alphanumeric()) {
        pool += 33;
    }
    if pool == 0 {
        pool = 26;
    }
    let entropy = len as f64 * (pool as f64).log2();
    let level = if entropy < 30.0 {
        "弱"
    } else if entropy < 50.0 {
        "中"
    } else if entropy < 70.0 {
        "强"
    } else {
        "极强"
    };
    PasswordAnalysis {
        length: len,
        entropy,
        level,
    }
}

pub(crate) fn now_hms() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let local = (secs + 8 * 3600) % 86400;
    format!(
        "{:02}:{:02}:{:02}",
        local / 3600,
        (local % 3600) / 60,
        local % 60
    )
}

fn strength_label(total: u128) -> &'static str {
    if total < 1_000_000 {
        "较小"
    } else if total < 1_000_000_000 {
        "中等"
    } else if total < 1_000_000_000_000 {
        "较大"
    } else {
        "极大"
    }
}

pub(crate) struct FileunLockApp {
    pub(crate) config: AppConfig,
    pub(crate) dark: bool,
    pub(crate) page: Page,
    pub(crate) file_input: Entity<InputState>,
    pub(crate) min_len_input: Entity<InputState>,
    pub(crate) max_len_input: Entity<InputState>,
    pub(crate) custom_charset_input: Entity<InputState>,
    pub(crate) wordlist_input: Entity<InputState>,
    pub(crate) mask_input: Entity<InputState>,
    pub(crate) charset_select: Entity<SelectState<Vec<&'static str>>>,
    pub(crate) mode: Mode,
    pub(crate) charset_index: usize,
    pub(crate) variants: bool,
    pub(crate) target: Option<TargetInfo>,
    pub(crate) analyzing: bool,
    pub(crate) analysis_error: Option<String>,
    pub(crate) task: Option<RunningTask>,
    pub(crate) status: RunStatus,
    pub(crate) total: u128,
    pub(crate) attempts: u64,
    pub(crate) speed: f64,
    pub(crate) elapsed_ms: u64,
    pub(crate) last_tick: Instant,
    pub(crate) last_attempts: u64,
    pub(crate) last_save: Instant,
    pub(crate) eta_hint: Option<String>,
    pub(crate) progress_hint: Option<f32>,
    pub(crate) gpu_name: Option<String>,
    pub(crate) hashcat: hashcat::HashcatInfo,
    pub(crate) ai_prefix_len: usize,
    pub(crate) result: Option<String>,
    pub(crate) result_analysis: Option<PasswordAnalysis>,
    pub(crate) dict_cache: Option<(String, u128)>,
    pub(crate) logs: Vec<LogLine>,
    pub(crate) log_scroll: ScrollHandle,
    pub(crate) resume: Option<SavedProgress>,
    pub(crate) perf: (f32, u64, u64),
    // batch
    pub(crate) batch_items: Vec<BatchItem>,
    pub(crate) batch_running: bool,
    pub(crate) batch_stop: Option<Arc<AtomicBool>>,
    pub(crate) batch_rx: Option<Receiver<BatchEvent>>,
    pub(crate) batch_map: Vec<usize>,
    // stats
    pub(crate) history: Vec<CrackRecord>,
    // tools
    pub(crate) tool_tab: usize,
    pub(crate) tool_input: Entity<InputState>,
    pub(crate) tool_input2: Entity<InputState>,
    pub(crate) tool_alg: Entity<SelectState<Vec<&'static str>>>,
    pub(crate) tool_output: String,
    pub(crate) tool_output_scroll: ScrollHandle,
    pub(crate) proc_rows: Vec<ProcRow>,
    pub(crate) proc_selected: Option<u32>,
    pub(crate) disk_rows: Vec<DiskRow>,
    pub(crate) sysinfo_text: String,
    // settings
    pub(crate) voice_success_input: Entity<InputState>,
    pub(crate) voice_fail_input: Entity<InputState>,
    pub(crate) music_success_input: Entity<InputState>,
    pub(crate) music_fail_input: Entity<InputState>,
    pub(crate) author_input: Entity<InputState>,
    pub(crate) slogan_input: Entity<InputState>,
    pub(crate) qq_input: Entity<InputState>,
    pub(crate) help_tab: usize,
    pub(crate) ecg_phase: f32,
    pub(crate) guide_open: bool,
    pub(crate) guide_step: usize,
    pub(crate) classic_open: bool,
    pub(crate) _subscriptions: Vec<Subscription>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct BatchItem {
    pub(crate) path: String,
    pub(crate) status: String,
    pub(crate) result: Option<String>,
    pub(crate) message: Option<String>,
    pub(crate) attempts: u64,
    pub(crate) elapsed_ms: u64,
}

impl FileunLockApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let config = AppConfig::load();
        let charset_index = config.charset.min(CHARSET_LABELS.len() - 1);
        let mode = Mode::from_key(&config.mode);
        let file_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("尚未选择文件，点击“浏览”或把文件拖入窗口")
        });
        let min_len_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(config.min_len.to_string())
        });
        let max_len_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(config.max_len.to_string())
        });
        let custom_charset_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("输入自定义字符，例如 abc123!@#")
                .default_value(config.custom_charset.clone())
        });
        let wordlist_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("留空则使用内置常用密码字典")
                .default_value(config.wordlist.clone())
        });
        let mask_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("例如 ?u?l?l?l?d?d?d?d")
                .default_value(config.mask.clone())
        });
        let charset_select = cx.new(|cx| {
            SelectState::new(
                CHARSET_LABELS.to_vec(),
                Some(IndexPath::new(charset_index)),
                window,
                cx,
            )
        });
        let tool_input = cx.new(|cx| InputState::new(window, cx).placeholder("输入文本"));
        let tool_input2 = cx.new(|cx| InputState::new(window, cx).placeholder("输入密码 / 口令"));
        let tool_alg = cx.new(|cx| {
            SelectState::new(
                vec!["MD5", "SHA1", "SHA256", "SHA512"],
                Some(IndexPath::default()),
                window,
                cx,
            )
        });
        let voice_success_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(config.voice_success.clone())
        });
        let voice_fail_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(config.voice_fail.clone())
        });
        let music_success_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("成功时播放的音乐文件（可选）")
                .default_value(config.music_success.clone())
        });
        let music_fail_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("失败时播放的音乐文件（可选）")
                .default_value(config.music_fail.clone())
        });
        let author_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(config.author.clone())
        });
        let slogan_input = cx.new(|cx| {
            InputState::new(window, cx).default_value(config.slogan.clone())
        });
        let qq_input = cx.new(|cx| InputState::new(window, cx).default_value(config.qq.clone()));

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe(
            &file_input,
            |this, _state, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.analyze_from_input(cx);
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &charset_select,
            |this, _state, event: &SelectEvent<Vec<&'static str>>, cx| {
                if let SelectEvent::Confirm(Some(value)) = event
                    && let Some(index) = CHARSET_LABELS.iter().position(|l| l == value)
                {
                    this.charset_index = index;
                    this.config.charset = index;
                    this.config.save();
                    cx.notify();
                }
            },
        ));
        for input in [
            &min_len_input,
            &max_len_input,
            &custom_charset_input,
            &wordlist_input,
            &mask_input,
        ] {
            subscriptions.push(cx.observe(input, |_this, _input, cx| {
                cx.notify();
            }));
        }
        subscriptions.push(cx.observe_window_bounds(window, |_this, _window, cx| {
            cx.notify();
        }));
        window.on_window_should_close(cx, |_window, _cx| {
            if crate::tray::exit_requested() {
                true
            } else {
                crate::tray::hide_main_window();
                false
            }
        });

        let history = stats::load_history();
        let batch_items = load_batch_queue();
        let resume = progress::load();

        let config_seen_guide = config.guide_seen;
        let mut app = Self {
            dark: config.dark,
            config,
            page: Page::Recovery,
            file_input,
            min_len_input,
            max_len_input,
            custom_charset_input,
            wordlist_input,
            mask_input,
            charset_select,
            mode,
            charset_index,
            variants: true,
            target: None,
            analyzing: false,
            analysis_error: None,
            task: None,
            status: RunStatus::Idle,
            total: 0,
            attempts: 0,
            speed: 0.0,
            elapsed_ms: 0,
            last_tick: Instant::now(),
            last_attempts: 0,
            last_save: Instant::now(),
            eta_hint: None,
            progress_hint: None,
            gpu_name: hashcat::gpu_name(),
            hashcat: hashcat::detect(),
            ai_prefix_len: builtin::ai_prefix("").len(),
            result: None,
            result_analysis: None,
            dict_cache: None,
            logs: Vec::new(),
            log_scroll: ScrollHandle::new(),
            resume,
            perf: (0.0, 0, 0),
            batch_items,
            batch_running: false,
            batch_stop: None,
            batch_rx: None,
            batch_map: Vec::new(),
            history,
            tool_tab: 0,
            tool_input,
            tool_input2,
            tool_alg,
            tool_output: String::new(),
            tool_output_scroll: ScrollHandle::new(),
            proc_rows: Vec::new(),
            proc_selected: None,
            disk_rows: Vec::new(),
            sysinfo_text: String::new(),
            voice_success_input,
            voice_fail_input,
            music_success_input,
            music_fail_input,
            author_input,
            slogan_input,
            qq_input,
            help_tab: 0,
            ecg_phase: 0.0,
            guide_open: !config_seen_guide,
            guide_step: 0,
            classic_open: false,
            _subscriptions: subscriptions,
        };
        app.variants = app.config.variants;
        app.log(LogLevel::Info, "FileunLock 已启动，文件仅在本机处理");
        if app.hashcat.exe.is_some() {
            app.log(
                LogLevel::Info,
                format!(
                    "已检测到 Hashcat {}",
                    app.hashcat.version.clone().unwrap_or_default()
                ),
            );
        }
        if let Some(g) = &app.gpu_name {
            app.log(LogLevel::Info, format!("显卡：{}", g));
        }
        app.start_ui_timer(cx);
        app.start_ecg_timer(cx);
        app
    }

    pub(crate) fn log(&mut self, level: LogLevel, text: impl Into<String>) {
        self.logs.push(LogLine {
            time: now_hms(),
            level,
            text: text.into(),
        });
        if self.logs.len() > 800 {
            self.logs.drain(0..200);
        }
        self.log_scroll.scroll_to_bottom();
    }

    pub(crate) fn save_config(&mut self, cx: &mut Context<Self>) {
        self.config.dark = self.dark;
        self.config.mode = self.mode.key().to_string();
        self.config.charset = self.charset_index;
        if let Ok(v) = self.min_len_input.read(cx).value().trim().parse::<usize>() {
            self.config.min_len = v;
        }
        if let Ok(v) = self.max_len_input.read(cx).value().trim().parse::<usize>() {
            self.config.max_len = v;
        }
        self.config.mask = self.mask_input.read(cx).value().to_string();
        self.config.wordlist = self.wordlist_input.read(cx).value().to_string();
        self.config.custom_charset = self.custom_charset_input.read(cx).value().to_string();
        self.config.variants = self.variants;
        self.config.save();
    }

    pub(crate) fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        self.dark = !self.dark;
        Theme::change(
            if self.dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            None,
            cx,
        );
        self.config.dark = self.dark;
        self.config.save();
        cx.notify();
    }

    pub(crate) fn apply_font_scale(&self, window: &mut Window) {
        let scale = self.config.font_scale.clamp(0.75, 1.5);
        window.set_rem_size(px(16.0 * scale));
    }

    pub(crate) fn adjust_font_scale(&mut self, dy: f32, cx: &mut Context<Self>) {
        if dy == 0.0 {
            return;
        }
        let delta = (-dy).clamp(-2.0, 2.0) * 0.05;
        let new_scale = ((self.config.font_scale + delta).clamp(0.75, 1.5) * 100.0).round() / 100.0;
        if (new_scale - self.config.font_scale).abs() > 0.001 {
            self.config.font_scale = new_scale;
            self.config.save();
            cx.notify();
        }
    }

    pub(crate) fn zoom_scroll(&mut self, ev: &ScrollEvent, cx: &mut Context<Self>) {
        if ev.modifiers.control {
            let dy = match &ev.delta {
                ScrollDelta::Lines(p) => p.y,
                ScrollDelta::Pixels(p) => p.y.as_f32() / 24.0,
            };
            self.adjust_font_scale(dy, cx);
            cx.stop_propagation();
        }
    }

    pub(crate) fn open_guide(&mut self, cx: &mut Context<Self>) {
        self.guide_step = 0;
        self.guide_open = true;
        cx.notify();
    }

    pub(crate) fn close_guide(&mut self, cx: &mut Context<Self>) {
        self.guide_open = false;
        self.config.guide_seen = true;
        self.config.save();
        cx.notify();
    }

    pub(crate) fn guide_next(&mut self, cx: &mut Context<Self>) {
        if self.guide_step + 1 >= crate::pages::modals::GUIDE_STEPS.len() {
            self.close_guide(cx);
        } else {
            self.guide_step += 1;
            cx.notify();
        }
    }

    pub(crate) fn guide_prev(&mut self, cx: &mut Context<Self>) {
        self.guide_step = self.guide_step.saturating_sub(1);
        cx.notify();
    }

    pub(crate) fn open_classic(&mut self, cx: &mut Context<Self>) {
        self.classic_open = true;
        cx.notify();
    }

    pub(crate) fn close_classic(&mut self, cx: &mut Context<Self>) {
        self.classic_open = false;
        cx.notify();
    }

    pub(crate) fn save_progress_now(&mut self, cx: &mut Context<Self>) {
        if let Some(idx) = self.task.as_ref().and_then(|t| t.next_index()) {
            self.save_progress(idx, cx);
            self.log(
                LogLevel::Info,
                format!("进度已保存（下一个候选序号：{}）", idx),
            );
        } else {
            self.log(
                LogLevel::Warn,
                "当前没有运行中的 CPU 任务，无法保存进度".to_string(),
            );
        }
        cx.notify();
    }

    pub(crate) fn load_progress_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.task.is_some() {
            self.log(LogLevel::Warn, "任务运行中，请先停止任务再恢复进度".to_string());
            cx.notify();
            return;
        }
        match progress::load() {
            Some(saved) => {
                self.classic_open = false;
                let path = PathBuf::from(saved.path.clone());
                self.set_file_path(path, window, cx);
            }
            None => {
                self.log(LogLevel::Warn, "没有找到已保存的进度".to_string());
                cx.notify();
            }
        }
    }

    pub(crate) fn clear_progress_now(&mut self, cx: &mut Context<Self>) {
        progress::clear();
        self.resume = None;
        self.log(LogLevel::Info, "已清除保存的进度".to_string());
        cx.notify();
    }

    pub(crate) fn start_ecg_timer(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut last = Instant::now();
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(60))
                    .await;
                let now = Instant::now();
                let dt = now.duration_since(last).as_secs_f32().min(0.2);
                last = now;
                let ok = this.update(cx, |this, cx| {
                    let running = this.task.is_some();
                    let speed = if running { 0.55 } else { 0.14 };
                    this.ecg_phase = (this.ecg_phase + dt * speed) % 1.0;
                    if this.page == Page::Recovery {
                        cx.notify();
                    }
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if self.task.is_some() {
            self.log(LogLevel::Warn, "任务进行中，无法切换恢复方式");
            cx.notify();
            return;
        }
        self.mode = mode;
        self.config.mode = mode.key().to_string();
        self.config.save();
        cx.notify();
    }

    pub(crate) fn set_page_by_name(&mut self, name: &str, cx: &mut Context<Self>) {
        let page = match name {
            "batch" => Page::Batch,
            "stats" => Page::Stats,
            "tools" => Page::Tools,
            "settings" => Page::Settings,
            "help" => Page::Help,
            _ => Page::Recovery,
        };
        self.set_page(page, cx);
    }

    pub(crate) fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        if page == Page::Tools {
            self.refresh_tools_data();
        }
        if page == Page::Stats {
            self.history = stats::load_history();
        }
        if page == Page::Help && !self.config.guide_seen {
            self.config.guide_seen = true;
            self.config.save();
        }
        cx.notify();
    }

    pub(crate) fn analyze_from_input(&mut self, cx: &mut Context<Self>) {
        let value = self.file_input.read(cx).value().trim().to_string();
        if value.is_empty() || self.task.is_some() {
            return;
        }
        let path = PathBuf::from(value);
        self.begin_analysis(path, cx);
    }

    pub(crate) fn choose_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.task.is_some() {
            self.log(LogLevel::Warn, "任务进行中，无法更换目标文件");
            cx.notify();
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择需要恢复密码的文件".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let picked = match receiver.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                _ => None,
            };
            if let Some(path) = picked {
                this.update_in(cx, |this, window, cx| this.set_file_path(path, window, cx))
                    .ok();
            }
        })
        .detach();
    }

    pub(crate) fn choose_wordlist(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择字典文件（每行一个密码）".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let picked = match receiver.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                _ => None,
            };
            if let Some(path) = picked {
                this.update_in(cx, |this, window, cx| {
                    let display = path.display().to_string();
                    this.wordlist_input
                        .update(cx, |state, cx| state.set_value(display, window, cx));
                    this.dict_cache = None;
                    this.log(LogLevel::Info, format!("已选择字典文件：{}", path.display()));
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    pub(crate) fn set_file_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let display = path.display().to_string();
        self.file_input.update(cx, |state, cx| {
            state.set_value(display.clone(), window, cx);
        });
        // Restore a saved checkpoint for this file, including its parameters.
        if let Some(saved) = progress::load()
            && saved.path == display
        {
            let idx = saved.charset_index.min(CHARSET_LABELS.len() - 1);
            self.charset_index = idx;
            self.charset_select.update(cx, |state, cx| {
                state.set_selected_index(Some(IndexPath::new(idx)), window, cx);
            });
            self.min_len_input
                .update(cx, |s, cx| s.set_value(saved.min_len.to_string(), window, cx));
            self.max_len_input
                .update(cx, |s, cx| s.set_value(saved.max_len.to_string(), window, cx));
            self.mask_input
                .update(cx, |s, cx| s.set_value(saved.mask.clone(), window, cx));
            self.wordlist_input
                .update(cx, |s, cx| s.set_value(saved.wordlist.clone(), window, cx));
            self.custom_charset_input.update(cx, |s, cx| {
                s.set_value(saved.custom_charset.clone(), window, cx)
            });
            self.variants = saved.variants;
            self.mode = Mode::from_key(&saved.mode);
            self.log(
                LogLevel::Info,
                format!(
                    "发现未完成进度（{}），已恢复参数，将从第 {} 个候选继续",
                    saved.saved_at, saved.next_index
                ),
            );
            self.resume = Some(saved);
        }
        self.begin_analysis(path, cx);
    }

    pub(crate) fn begin_analysis(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.target = None;
        self.analysis_error = None;
        self.analyzing = true;
        self.result = None;
        self.result_analysis = None;
        self.status = RunStatus::Idle;
        self.attempts = 0;
        self.speed = 0.0;
        self.elapsed_ms = 0;
        self.total = 0;
        if let Some(saved) = &self.resume
            && saved.path != path.display().to_string()
        {
            self.resume = None;
        }
        self.log(LogLevel::Info, format!("正在分析：{}", path.display()));
        cx.notify();

        cx.spawn(async move |this, cx| {
            let task_path = path.clone();
            let task = cx.background_executor().spawn(async move {
                let Some(format) = Format::from_path(&task_path) else {
                    return Err(
                        "不支持的文件类型：仅支持 zip / 7z / rar / pdf / docx / xlsx / pptx / doc / ppt"
                            .to_string(),
                    );
                };
                let verifier = Verifier::new(&task_path, format)?;
                let size = verifier.size();
                match verifier.probe() {
                    ProbeResult::Encrypted => Ok((format, size, true)),
                    ProbeResult::Unencrypted => Ok((format, size, false)),
                    ProbeResult::Invalid(msg) => Err(msg),
                }
            });
            let res = task.await;
            let _ = this.update(cx, |this, cx| {
                this.analyzing = false;
                match res {
                    Ok((format, size, encrypted)) => {
                        this.target = Some(TargetInfo {
                            path: path.clone(),
                            format,
                            size,
                            encrypted,
                        });
                        this.log(
                            LogLevel::Info,
                            format!(
                                "已识别 {} 文件 · {} · {}",
                                format.label(),
                                format_size(size),
                                if encrypted { "已加密" } else { "未加密" }
                            ),
                        );
                        if !encrypted {
                            this.log(
                                LogLevel::Warn,
                                "该文件未检测到密码保护，无需恢复".to_string(),
                            );
                        }
                    }
                    Err(msg) => {
                        this.analysis_error = Some(msg.clone());
                        this.log(LogLevel::Error, msg);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn current_request(&mut self, cx: &mut Context<Self>) -> TaskRequest {
        let min_len = self
            .min_len_input
            .read(cx)
            .value()
            .trim()
            .parse::<usize>()
            .unwrap_or(0);
        let max_len = self
            .max_len_input
            .read(cx)
            .value()
            .trim()
            .parse::<usize>()
            .unwrap_or(0);
        let charset = if self.charset_index == CUSTOM_CHARSET_INDEX {
            self.custom_charset_input.read(cx).value().to_string()
        } else {
            preset_chars(self.charset_index).unwrap_or_default()
        };
        let wordlist_text = self.wordlist_input.read(cx).value().trim().to_string();
        TaskRequest {
            mode: self.mode,
            charset,
            min_len,
            max_len,
            mask: self.mask_input.read(cx).value().to_string(),
            wordlist_path: if wordlist_text.is_empty() {
                None
            } else {
                Some(PathBuf::from(wordlist_text))
            },
            variants: self.variants,
            threads: 0,
        }
    }

    pub(crate) fn compute_estimate(&mut self, cx: &mut Context<Self>) -> Estimate {
        let brute_total = match self.mode {
            Mode::Brute | Mode::Ai | Mode::Gpu | Mode::Hybrid => {
                let min = self.min_len_input.read(cx).value().trim().parse::<usize>();
                let max = self.max_len_input.read(cx).value().trim().parse::<usize>();
                match (min, max) {
                    (Ok(min), Ok(max)) if min >= 1 && max >= min && max <= 32 => {
                        let chars: Vec<char> = if self.charset_index == CUSTOM_CHARSET_INDEX {
                            dedup_chars(&self.custom_charset_input.read(cx).value())
                        } else {
                            preset_chars(self.charset_index)
                                .map(|s| dedup_chars(&s))
                                .unwrap_or_default()
                        };
                        if chars.is_empty() {
                            Err("请输入自定义字符集".to_string())
                        } else {
                            let base = chars.len() as u128;
                            let mut total: u128 = 0;
                            for len in min..=max {
                                total = total.saturating_add(pow_sat(base, len));
                            }
                            Ok(total)
                        }
                    }
                    _ => Err("请输入有效的长度范围（1 - 32）".to_string()),
                }
            }
            _ => Ok(0),
        };

        match self.mode {
            Mode::Brute | Mode::Gpu => match brute_total {
                Ok(total) => Estimate {
                    total: Some(total),
                    strength: strength_label(total),
                    hint: None,
                },
                Err(e) => Estimate {
                    total: None,
                    strength: "—",
                    hint: Some(e),
                },
            },
            Mode::Mask => {
                let mask = self.mask_input.read(cx).value().to_string();
                match parse_mask(&mask) {
                    Ok(p) => Estimate {
                        total: Some(p.total),
                        strength: strength_label(p.total),
                        hint: None,
                    },
                    Err(e) => Estimate {
                        total: None,
                        strength: "—",
                        hint: Some(e),
                    },
                }
            }
            Mode::Dictionary => match self.dict_estimate(cx) {
                Some(v) => Estimate {
                    total: Some(v),
                    strength: strength_label(v),
                    hint: None,
                },
                None => Estimate {
                    total: None,
                    strength: "—",
                    hint: Some("无法读取字典文件".into()),
                },
            },
            Mode::Ai => match brute_total {
                Ok(bt) => {
                    let total = (self.ai_prefix_len as u128).saturating_add(bt);
                    Estimate {
                        total: Some(total),
                        strength: strength_label(total),
                        hint: None,
                    }
                }
                Err(e) => Estimate {
                    total: None,
                    strength: "—",
                    hint: Some(e),
                },
            },
            Mode::Hybrid => match brute_total {
                Ok(bt) => match self.dict_estimate(cx) {
                    Some(d) => {
                        let total = d.saturating_add(bt);
                        Estimate {
                            total: Some(total),
                            strength: strength_label(total),
                            hint: None,
                        }
                    }
                    None => Estimate {
                        total: None,
                        strength: "—",
                        hint: Some("无法读取字典文件".into()),
                    },
                },
                Err(e) => Estimate {
                    total: None,
                    strength: "—",
                    hint: Some(e),
                },
            },
        }
    }

    pub(crate) fn dict_estimate(&mut self, cx: &mut Context<Self>) -> Option<u128> {
        let path = self.wordlist_input.read(cx).value().trim().to_string();
        if path.is_empty() {
            let base = builtin::common_passwords();
            return Some(if self.variants {
                builtin::expand_variants(&base).len() as u128
            } else {
                base.len() as u128
            });
        }
        let key = format!("{path}|{}", self.variants);
        if let Some((k, v)) = &self.dict_cache
            && *k == key
        {
            return Some(*v);
        }
        let meta = std::fs::metadata(&path).ok()?;
        if meta.len() > 8 * 1024 * 1024 {
            return None;
        }
        let content = std::fs::read_to_string(&path).ok()?;
        let lines = content
            .lines()
            .filter(|l| !l.trim_end_matches(['\r', '\n']).is_empty())
            .count() as u128;
        let total = if self.variants {
            lines.saturating_mul(17)
        } else {
            lines
        };
        self.dict_cache = Some((key, total));
        Some(total)
    }

    pub(crate) fn start_task(&mut self, cx: &mut Context<Self>) {
        if self.task.is_some() {
            return;
        }
        if self.analyzing {
            self.log(LogLevel::Warn, "文件分析中，请稍候".to_string());
            cx.notify();
            return;
        }
        let Some(target) = self.target.clone() else {
            self.log(
                LogLevel::Error,
                self.analysis_error
                    .clone()
                    .unwrap_or_else(|| "请先选择一个加密文件".to_string()),
            );
            cx.notify();
            return;
        };
        if !target.encrypted {
            self.log(LogLevel::Warn, "目标文件未加密，无需恢复".to_string());
            cx.notify();
            return;
        }
        let request = self.current_request(cx);
        let resume_idx = self
            .resume
            .as_ref()
            .filter(|s| {
                s.path == target.path.display().to_string()
                    && s.mode == request.mode.key()
                    && s.min_len == request.min_len
                    && s.max_len == request.max_len
                    && s.mask == request.mask
                    && s.variants == request.variants
                    && s.charset_index == self.charset_index
            })
            .map(|s| s.next_index as u128);
        let min_len = request.min_len;
        let max_len = request.max_len;
        let charset = request.charset.clone();
        match plan(request, &target.path, target.format) {
            Ok(mut task_plan) => {
                if let Some(idx) = resume_idx
                    && let TaskPlan::Cpu(ref mut p) = task_plan
                {
                    p.start_index = idx.min(p.total);
                    self.log(
                        LogLevel::Info,
                        format!("从断点继续：跳过前 {} 个候选", p.start_index),
                    );
                }
                let (summary, total) = task_plan.summary();
                let running = RunningTask::spawn(task_plan);
                self.task = Some(running);
                self.status = RunStatus::Running;
                self.total = total;
                self.attempts = 0;
                self.speed = 0.0;
                self.elapsed_ms = 0;
                self.last_tick = Instant::now();
                self.last_attempts = 0;
                self.last_save = Instant::now();
                self.eta_hint = None;
                self.progress_hint = None;
                self.result = None;
                self.result_analysis = None;
                self.log(LogLevel::Info, format!("开始任务：{}", summary));
                if self.mode == Mode::Gpu {
                    let hc_exe = self.hashcat.exe.clone();
                    let hc_version = self.hashcat.version.clone().unwrap_or_default();
                    let gpu = self.gpu_name.clone();
                    match (hc_exe, gpu) {
                        (Some(exe), gpu) => {
                            self.log(
                                LogLevel::Info,
                                format!("GPU 引擎：Hashcat {} · {}", hc_version, exe.display()),
                            );
                            if let Some(g) = gpu {
                                self.log(LogLevel::Info, format!("显卡：{}", g));
                            }
                        }
                        (None, gpu) => {
                            if target.format == Format::Zip {
                                self.log(
                                    LogLevel::Info,
                                    format!(
                                        "未检测到 Hashcat，ZIP 将使用内置 GPU 内核{}",
                                        gpu.as_ref().map(|g| format!("（{}）", g)).unwrap_or_default()
                                    ),
                                );
                            } else {
                                self.log(
                                    LogLevel::Warn,
                                    "未检测到 Hashcat，GPU 模式回退为 CPU 破解（安装 Hashcat 后可启用 GPU）"
                                        .to_string(),
                                );
                            }
                        }
                    }
                }
                if total > 0 {
                    self.log(LogLevel::Info, format!("候选总数 {}", format_count(total)));
                }
                self.save_config(cx);
                self.spawn_poll(cx);
            }
            Err(msg) => {
                self.status = RunStatus::Error(msg.clone());
                self.log(LogLevel::Error, msg);
            }
        }
        let _ = (min_len, max_len, charset);
        cx.notify();
    }

    pub(crate) fn spawn_poll(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let keep_going = match this.update(cx, |this, cx| this.tick(cx)) {
                    Ok(keep) => keep,
                    Err(_) => false,
                };
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn start_ui_timer(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(1000))
                    .await;
                let ok = this.update(cx, |this, cx| {
                    this.perf = tools::perf_snapshot();
                    if this.batch_running {
                        this.poll_batch(cx);
                    }
                    cx.notify();
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn tick(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(snap) = self.task.as_ref().map(|t| t.snapshot()) else {
            return false;
        };
        let attempts = snap.attempts;
        let elapsed = snap.elapsed_ms;
        let paused = snap.paused;
        if snap.total > 0 {
            self.total = snap.total;
        }
        self.progress_hint = snap.progress_percent;
        self.eta_hint = snap.eta_hint.clone();
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f64();
        if dt >= 0.08 {
            let delta = attempts.saturating_sub(self.last_attempts);
            if paused {
                self.speed = 0.0;
            } else if let Some(v) = snap.speed_hint {
                self.speed = v;
            } else {
                self.speed = delta as f64 / dt;
            }
            self.last_tick = now;
            self.last_attempts = attempts;
        }
        self.attempts = attempts;
        self.elapsed_ms = elapsed;

        // Auto-save checkpoint for native CPU tasks.
        if now.duration_since(self.last_save) >= Duration::from_secs(1) && !paused {
            let next_idx = self.task.as_ref().and_then(|t| t.next_index());
            if let Some(idx) = next_idx {
                self.last_save = now;
                self.save_progress(idx, cx);
            }
        }

        if let Some(outcome) = self.task.as_ref().and_then(|t| t.poll()) {
            self.task = None;
            self.progress_hint = None;
            self.eta_hint = None;
            match outcome {
                Outcome::Found {
                    password,
                    attempts,
                    elapsed_ms,
                } => {
                    self.attempts = attempts;
                    self.elapsed_ms = elapsed_ms;
                    self.speed = 0.0;
                    self.status = RunStatus::Found;
                    self.result_analysis = Some(analyze_password(&password));
                    self.result = Some(password.clone());
                    self.log(
                        LogLevel::Success,
                        format!(
                            "找到密码：{}（尝试 {} 次，用时 {}）",
                            password,
                            format_count(attempts as u128),
                            format_duration(elapsed_ms as f64 / 1000.0)
                        ),
                    );
                    progress::clear();
                    self.resume = None;
                    self.record_history(true, Some(password.clone()), attempts, elapsed_ms);
                    self.export_result_report();
                    self.announce(true);
                }
                Outcome::Exhausted {
                    attempts,
                    elapsed_ms,
                } => {
                    self.attempts = attempts;
                    self.elapsed_ms = elapsed_ms;
                    self.speed = 0.0;
                    self.status = RunStatus::Exhausted;
                    self.log(
                        LogLevel::Warn,
                        format!(
                            "候选空间已穷举完毕，未找到密码（尝试 {} 次，用时 {}）",
                            format_count(attempts as u128),
                            format_duration(elapsed_ms as f64 / 1000.0)
                        ),
                    );
                    progress::clear();
                    self.resume = None;
                    self.record_history(false, None, attempts, elapsed_ms);
                    self.announce(false);
                }
                Outcome::Stopped {
                    attempts,
                    elapsed_ms,
                } => {
                    self.attempts = attempts;
                    self.elapsed_ms = elapsed_ms;
                    self.speed = 0.0;
                    self.status = RunStatus::Stopped;
                    self.log(LogLevel::Warn, "任务已停止（进度已保存，可稍后继续）".to_string());
                }
                Outcome::Error {
                    message,
                    attempts,
                    elapsed_ms,
                } => {
                    self.attempts = attempts;
                    self.elapsed_ms = elapsed_ms;
                    self.speed = 0.0;
                    self.status = RunStatus::Error(message.clone());
                    self.log(LogLevel::Error, format!("任务出错：{}", message));
                    self.announce(false);
                }
            }
            cx.notify();
            return false;
        }
        cx.notify();
        true
    }

    pub(crate) fn save_progress(&mut self, next_index: u128, cx: &mut Context<Self>) {
        let Some(target) = &self.target else {
            return;
        };
        let saved = SavedProgress {
            path: target.path.display().to_string(),
            mode: self.mode.key().to_string(),
            charset_index: self.charset_index,
            min_len: self.min_len_input.read(cx).value().trim().parse::<usize>().unwrap_or(0),
            max_len: self.max_len_input.read(cx).value().trim().parse::<usize>().unwrap_or(0),
            mask: self.mask_input.read(cx).value().to_string(),
            wordlist: self.wordlist_input.read(cx).value().to_string(),
            variants: self.variants,
            custom_charset: self.custom_charset_input.read(cx).value().to_string(),
            next_index: next_index.min(u64::MAX as u128) as u64,
            attempts: self.attempts,
            saved_at: stats::now_string(),
        };
        progress::save(&saved);
        self.resume = Some(saved);
    }

    pub(crate) fn record_history(
        &mut self,
        success: bool,
        password: Option<String>,
        attempts: u64,
        duration_ms: u64,
    ) {
        let Some(target) = &self.target else {
            return;
        };
        let record = CrackRecord {
            time: stats::now_string(),
            file: target
                .path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| target.path.display().to_string()),
            format: target.format.label().to_string(),
            mode: self.mode.label().to_string(),
            success,
            password,
            attempts,
            duration_ms,
        };
        stats::add_record(record);
        self.history = stats::load_history();
    }

    pub(crate) fn export_result_report(&mut self) -> Option<PathBuf> {
        let password = self.result.clone()?;
        let target = self.target.as_ref()?;
        let dir = stats::data_dir().join("results");
        let _ = std::fs::create_dir_all(&dir);
        let stem = target
            .path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "result".into());
        let path = dir.join(format!("{}_cracked.txt", stem));
        let analysis = analyze_password(&password);
        let content = format!(
            "FileunLock v1.0.0 - 恢复结果\n==============================\n时间：{}\n文件：{}\n格式：{}\n大小：{}\n模式：{}\n密码：{}\n密码长度：{}\n估算熵值：{:.1} bits（{}）\n尝试次数：{}\n耗时：{}\n==============================\n",
            stats::now_string(),
            target.path.display(),
            target.format.label(),
            format_size(target.size),
            self.mode.label(),
            password,
            analysis.length,
            analysis.entropy,
            analysis.level,
            format_count(self.attempts as u128),
            format_duration(self.elapsed_ms as f64 / 1000.0)
        );
        match std::fs::write(&path, content) {
            Ok(_) => {
                self.log(LogLevel::Info, format!("结果已保存：{}", path.display()));
                Some(path)
            }
            Err(e) => {
                self.log(LogLevel::Error, format!("保存结果失败：{e}"));
                None
            }
        }
    }

    pub(crate) fn announce(&mut self, success: bool) {
        if !self.config.voice_enabled {
            return;
        }
        let text = if success {
            self.config.voice_success.clone()
        } else {
            self.config.voice_fail.clone()
        };
        let music = if success {
            self.config.music_success.clone()
        } else {
            self.config.music_fail.clone()
        };
        std::thread::spawn(move || {
            if !text.trim().is_empty() {
                voice::speak(&text);
            }
            if !music.trim().is_empty() {
                voice::play_music(&music);
            }
        });
    }

    pub(crate) fn toggle_pause(&mut self, cx: &mut Context<Self>) {
        let Some(task) = self.task.as_ref() else {
            return;
        };
        let paused = task.snapshot().paused;
        if paused {
            task.resume();
            self.status = RunStatus::Running;
            self.log(LogLevel::Info, "继续任务".to_string());
        } else {
            task.pause();
            self.status = RunStatus::Paused;
            self.speed = 0.0;
            self.log(LogLevel::Info, "已暂停任务".to_string());
        }
        cx.notify();
    }

    pub(crate) fn stop_task(&mut self, cx: &mut Context<Self>) {
        if let Some(task) = self.task.as_ref() {
            task.stop();
            self.log(LogLevel::Info, "正在停止任务…".to_string());
            cx.notify();
        }
    }

    pub(crate) fn copy_password(&mut self, cx: &mut Context<Self>) {
        if let Some(password) = self.result.clone() {
            cx.write_to_clipboard(ClipboardItem::new_string(password));
            self.log(LogLevel::Info, "密码已复制到剪贴板".to_string());
            cx.notify();
        }
    }

    pub(crate) fn progress_percent(&self) -> f32 {
        if let Some(p) = self.progress_hint {
            return p.clamp(0.0, 100.0);
        }
        if self.total == 0 || self.total > u64::MAX as u128 {
            return 0.0;
        }
        ((self.attempts as f64 / self.total as f64) * 100.0).clamp(0.0, 100.0) as f32
    }

    pub(crate) fn eta_text(&self) -> String {
        if let Some(eta) = &self.eta_hint
            && !eta.is_empty()
        {
            return eta.clone();
        }
        if self.task.is_none()
            || self.speed <= 0.0
            || self.total == 0
            || self.total > u64::MAX as u128
        {
            return "—".into();
        }
        let remaining = (self.total as u64).saturating_sub(self.attempts);
        format_duration(remaining as f64 / self.speed)
    }

    pub(crate) fn status_title(&self) -> String {
        match &self.status {
            RunStatus::Idle => {
                if self.analyzing {
                    "正在分析文件…".into()
                } else {
                    "准备就绪".into()
                }
            }
            RunStatus::Running => "正在恢复密码…".into(),
            RunStatus::Paused => "已暂停".into(),
            RunStatus::Found => "密码已找到".into(),
            RunStatus::Exhausted => "未找到匹配密码".into(),
            RunStatus::Stopped => "已停止".into(),
            RunStatus::Error(_) => "任务出错".into(),
        }
    }

    pub(crate) fn status_bar_text(&self) -> String {
        if self.analyzing {
            return "正在分析文件…".into();
        }
        if let Some(err) = &self.analysis_error {
            return err.clone();
        }
        match &self.status {
            RunStatus::Idle => match &self.target {
                Some(t) if t.encrypted => format!("就绪 · {} · 等待开始", t.path.display()),
                Some(_) => "文件未加密，无需恢复".into(),
                None => "就绪 · 请选择需要恢复密码的文件".into(),
            },
            RunStatus::Running => "正在恢复 · 可以随时暂停或停止".into(),
            RunStatus::Paused => "已暂停 · 点击“继续恢复”恢复运行".into(),
            RunStatus::Found => "恢复成功 · 请妥善保管密码".into(),
            RunStatus::Exhausted => "候选空间已穷举 · 可调整参数后重试".into(),
            RunStatus::Stopped => "任务已停止 · 进度已保存".into(),
            RunStatus::Error(msg) => msg.clone(),
        }
    }

    // ---------- Batch ----------
    pub(crate) fn add_batch_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("选择需要批量恢复的文件".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let picked = match receiver.await {
                Ok(Ok(Some(paths))) => paths,
                _ => Vec::new(),
            };
            if !picked.is_empty() {
                this.update_in(cx, |this, _window, cx| {
                    for p in picked {
                        let s = p.display().to_string();
                        if !this.batch_items.iter().any(|it| it.path == s) {
                            this.batch_items.push(BatchItem {
                                path: s,
                                status: "等待".into(),
                                result: None,
                                message: None,
                                attempts: 0,
                                elapsed_ms: 0,
                            });
                        }
                    }
                    this.save_batch();
                    this.log(
                        LogLevel::Info,
                        format!("批量队列现有 {} 个文件", this.batch_items.len()),
                    );
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    pub(crate) fn save_batch(&self) {
        let dir = stats::data_dir();
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(json) = serde_json::to_string_pretty(&self.batch_items) {
            let _ = std::fs::write(dir.join("batch_queue.json"), json);
        }
    }

    pub(crate) fn remove_batch_item(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.batch_running {
            return;
        }
        if index < self.batch_items.len() {
            self.batch_items.remove(index);
            self.save_batch();
            cx.notify();
        }
    }

    pub(crate) fn clear_batch(&mut self, cx: &mut Context<Self>) {
        if self.batch_running {
            return;
        }
        self.batch_items.clear();
        self.save_batch();
        cx.notify();
    }

    pub(crate) fn start_batch(&mut self, cx: &mut Context<Self>) {
        if self.batch_running {
            return;
        }
        if self.task.is_some() {
            self.log(LogLevel::Warn, "请先停止当前的恢复任务".to_string());
            cx.notify();
            return;
        }
        self.batch_map.clear();
        let mut paths = Vec::new();
        for (i, item) in self.batch_items.iter_mut().enumerate() {
            if item.status == "已完成" {
                continue;
            }
            item.status = "等待".into();
            item.result = None;
            item.message = None;
            item.attempts = 0;
            item.elapsed_ms = 0;
            paths.push(PathBuf::from(&item.path));
            self.batch_map.push(i);
        }
        if paths.is_empty() {
            self.log(LogLevel::Info, "批量队列中没有待处理的文件".to_string());
            cx.notify();
            return;
        }
        let request = self.current_request(cx);
        let (tx, rx) = std::sync::mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        batch::spawn_batch(paths, request, stop.clone(), tx);
        self.batch_rx = Some(rx);
        self.batch_stop = Some(stop);
        self.batch_running = true;
        self.save_batch();
        self.log(
            LogLevel::Info,
            format!("批量队列开始，共 {} 个文件（使用当前恢复参数）", self.batch_map.len()),
        );
        cx.notify();
    }

    pub(crate) fn stop_batch(&mut self, cx: &mut Context<Self>) {
        if let Some(stop) = &self.batch_stop {
            stop.store(true, Ordering::Release);
            self.log(LogLevel::Warn, "正在停止批量队列…".to_string());
            cx.notify();
        }
    }

    pub(crate) fn poll_batch(&mut self, cx: &mut Context<Self>) {
        let mut events = Vec::new();
        if let Some(rx) = &self.batch_rx {
            while let Ok(ev) = rx.try_recv() {
                events.push(ev);
            }
        }
        for ev in events {
            match ev {
                BatchEvent::Started { index } => {
                    if let Some(&i) = self.batch_map.get(index)
                        && let Some(it) = self.batch_items.get_mut(i)
                    {
                        it.status = "处理中".into();
                    }
                }
                BatchEvent::Progress {
                    index,
                    attempts,
                    elapsed_ms,
                    ..
                } => {
                    if let Some(&i) = self.batch_map.get(index)
                        && let Some(it) = self.batch_items.get_mut(i)
                    {
                        it.attempts = attempts;
                        it.elapsed_ms = elapsed_ms;
                    }
                }
                BatchEvent::Finished {
                    index,
                    outcome,
                    format,
                    elapsed_ms,
                } => {
                    let mut log_line = None;
                    let mut record = None;
                    if let Some(&i) = self.batch_map.get(index)
                        && let Some(it) = self.batch_items.get_mut(i)
                    {
                        it.elapsed_ms = elapsed_ms;
                        match &outcome {
                            Outcome::Found {
                                password, attempts, ..
                            } => {
                                it.status = "已完成".into();
                                it.result = Some(password.clone());
                                it.attempts = *attempts;
                                log_line = Some((
                                    LogLevel::Success,
                                    format!("[批量] {} → 密码 {}", it.path, password),
                                ));
                                record = Some(CrackRecord {
                                    time: stats::now_string(),
                                    file: it.path.clone(),
                                    format: format.clone(),
                                    mode: self.mode.label().to_string(),
                                    success: true,
                                    password: Some(password.clone()),
                                    attempts: *attempts,
                                    duration_ms: elapsed_ms,
                                });
                            }
                            Outcome::Exhausted { attempts, .. } => {
                                it.attempts = *attempts;
                                if *attempts == 0 {
                                    it.status = "未加密".into();
                                    log_line = Some((
                                        LogLevel::Warn,
                                        format!("[批量] {} → 未加密，已跳过", it.path),
                                    ));
                                } else {
                                    it.status = "未找到".into();
                                    log_line = Some((
                                        LogLevel::Warn,
                                        format!("[批量] {} → 未找到密码", it.path),
                                    ));
                                }
                            }
                            Outcome::Stopped { .. } => {
                                it.status = "已停止".into();
                            }
                            Outcome::Error { message, .. } => {
                                it.status = "失败".into();
                                it.message = Some(message.clone());
                                log_line = Some((
                                    LogLevel::Error,
                                    format!("[批量] {} → 失败：{}", it.path, message),
                                ));
                            }
                        }
                    }
                    if let Some((lvl, line)) = log_line {
                        self.log(lvl, line);
                    }
                    if let Some(r) = record {
                        stats::add_record(r);
                        self.history = stats::load_history();
                    }
                }
            }
        }
        let stopping = self
            .batch_stop
            .as_ref()
            .map(|s| s.load(Ordering::Acquire))
            .unwrap_or(false);
        let all_done = self.batch_map.iter().all(|&i| {
            self.batch_items
                .get(i)
                .map(|it| {
                    matches!(
                        it.status.as_str(),
                        "已完成" | "未找到" | "失败" | "未加密" | "已停止"
                    )
                })
                .unwrap_or(true)
        });
        if stopping {
            for &i in &self.batch_map {
                if let Some(it) = self.batch_items.get_mut(i)
                    && it.status == "等待"
                {
                    it.status = "已停止".into();
                }
            }
        }
        let no_active = !self
            .batch_items
            .iter()
            .any(|it| it.status == "处理中");
        if all_done || (stopping && no_active) {
            self.batch_running = false;
            self.batch_rx = None;
            self.batch_stop = None;
            self.save_batch();
            self.log(LogLevel::Info, "批量队列已结束".to_string());
            cx.notify();
        }
    }

    pub(crate) fn refresh_tools_data(&mut self) {
        self.proc_rows = tools::process_list();
        self.disk_rows = tools::disk_list();
        self.sysinfo_text = tools::system_info_text();
    }

    pub(crate) fn export_gpu_diagnostics(&mut self, cx: &mut Context<Self>) {
        let dir = stats::data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("gpu_diagnostics.json");
        let report = serde_json::json!({
            "time": stats::now_string(),
            "gpu": self.gpu_name,
            "hashcat": {
                "detected": self.hashcat.exe.is_some(),
                "exe": self.hashcat.exe.as_ref().map(|p| p.display().to_string()),
                "version": self.hashcat.version,
            },
            "native_gpu": {
                "zip": "wgpu compute shader (ZipCrypto + WinZip AES)",
                "adapter": "DX12 / Vulkan high-performance adapter",
            },
        });
        match std::fs::write(&path, serde_json::to_string_pretty(&report).unwrap_or_default()) {
            Ok(_) => self.log(LogLevel::Info, format!("GPU 诊断已导出：{}", path.display())),
            Err(e) => self.log(LogLevel::Error, format!("导出 GPU 诊断失败：{e}")),
        }
        cx.notify();
    }
}

fn load_batch_queue() -> Vec<BatchItem> {
    std::fs::read_to_string(stats::data_dir().join("batch_queue.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

// ---------- Shell rendering ----------
impl FileunLockApp {
    pub(crate) fn card(&self, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
    }

    pub(crate) fn section_title(&self, icon: IconName, title: &str, cx: &Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(Icon::new(icon).with_size(px(15.)).text_color(muted))
            .child(
                Label::new(title.to_string())
                    .id(SharedString::from(format!("section-{}", title)))
                    .text_sm()
                    .font_weight(FontWeight(600.)),
            )
            .into_any_element()
    }

    pub(crate) fn stat_block(&self, label: &str, value: String, cx: &Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        div()
            .flex()
            .flex_col()
            .gap_1()
            .flex_1()
            .min_w_0()
            .child(
                Label::new(label.to_string())
                    .id(SharedString::from(format!("stat-label-{}", label)))
                    .text_xs()
                    .text_color(muted),
            )
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight(600.))
                    .child(value),
            )
            .into_any_element()
    }

    pub(crate) fn render_title_bar(&self, maximized: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let bg = theme.title_bar;
        let border = theme.title_bar_border;
        let fg = theme.foreground;
        let muted = theme.muted_foreground;
        let primary = theme.primary;
        let hover_bg = theme.secondary_hover;
        let danger = theme.danger;
        let danger_fg = theme.danger_foreground;
        let icon = if self.dark { IconName::Sun } else { IconName::Moon };

        let theme_button = div()
            .id("theme-toggle")
            .h_full()
            .w(px(44.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_color(muted)
            .hover(move |style| style.bg(hover_bg).text_color(fg))
            .on_click(cx.listener(
                |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                    this.toggle_theme(cx);
                },
            ))
            .child(Icon::new(icon).with_size(px(16.)));

        let min_button = self.window_button(
            "win-min",
            IconName::WindowMinimize,
            WindowControlArea::Min,
            false,
            muted,
            hover_bg,
            fg,
            danger,
            danger_fg,
        );
        let max_button = self.window_button(
            "win-max",
            if maximized {
                IconName::WindowRestore
            } else {
                IconName::WindowMaximize
            },
            WindowControlArea::Max,
            false,
            muted,
            hover_bg,
            fg,
            danger,
            danger_fg,
        );
        let close_button = self.window_button(
            "win-close",
            IconName::WindowClose,
            WindowControlArea::Close,
            true,
            muted,
            hover_bg,
            fg,
            danger,
            danger_fg,
        );

        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(44.))
            .w_full()
            .flex_shrink_0()
            .bg(bg)
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .pl_4()
                    .window_control_area(WindowControlArea::Drag)
                    .child(Icon::new(IconName::File).with_size(px(18.)).text_color(primary))
                    .child(
                        Label::new("FileunLock")
                            .font_weight(FontWeight(700.))
                            .text_color(fg),
                    )
                    .child(Label::new("v1.0.0").text_xs().text_color(muted)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .h_full()
                    .flex_shrink_0()
                    .child(theme_button)
                    .child(min_button)
                    .child(max_button)
                    .child(close_button),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn window_button(
        &self,
        id: &'static str,
        icon: IconName,
        area: WindowControlArea,
        is_close: bool,
        muted: Hsla,
        hover_bg: Hsla,
        fg: Hsla,
        danger: Hsla,
        danger_fg: Hsla,
    ) -> AnyElement {
        let bg = if is_close { danger } else { hover_bg };
        let hover_fg = if is_close { danger_fg } else { fg };
        div()
            .id(id)
            .h_full()
            .w(px(46.))
            .flex()
            .items_center()
            .justify_center()
            .text_color(muted)
            .window_control_area(area)
            .hover(move |style| style.bg(bg).text_color(hover_fg))
            .child(Icon::new(icon).with_size(px(15.)))
            .into_any_element()
    }

    pub(crate) fn render_sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let fg = theme.foreground;
        let muted = theme.muted_foreground;
        let hover_bg = theme.secondary_hover;
        let active_bg = theme.muted;
        let primary = theme.primary;
        let items = [
            (Page::Recovery, IconName::Search, "恢复", "ctrl-1"),
            (Page::Batch, IconName::Inbox, "批量队列", "ctrl-2"),
            (Page::Stats, IconName::ChartPie, "统计", "ctrl-3"),
            (Page::Tools, IconName::Settings2, "工具箱", "ctrl-4"),
            (Page::Settings, IconName::Settings, "设置", "ctrl-5"),
            (Page::Help, IconName::Info, "帮助", "ctrl-6"),
        ];
        div()
            .flex()
            .flex_col()
            .gap_1()
            .w(px(168.))
            .flex_shrink_0()
            .h_full()
            .p_2()
            .border_r_1()
            .border_color(theme.border)
            .bg(theme.background)
            .children(items.into_iter().map(|(page, icon, label, shortcut)| {
                let active = self.page == page;
                div()
                    .id(SharedString::from(format!("nav-{}", label)))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .h(px(36.))
                    .px_3()
                    .rounded_md()
                    .cursor_pointer()
                    .text_sm()
                    .font_weight(FontWeight(if active { 600. } else { 400. }))
                    .text_color(if active { fg } else { muted })
                    .bg(if active { active_bg } else { theme.background })
                    .when(!active, |this| {
                        this.hover(move |style| style.bg(hover_bg).text_color(fg))
                    })
                    .on_click(cx.listener(
                        move |this: &mut Self, _: &ClickEvent, _w: &mut Window, cx: &mut Context<Self>| {
                            this.set_page(page, cx);
                        },
                    ))
                    .child(
                        Icon::new(icon)
                            .with_size(px(16.))
                            .text_color(if active { primary } else { muted }),
                    )
                    .child(label)
                    .when(active, |this| {
                        this.child(div().flex_1()).child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(shortcut),
                        )
                    })
            }))
            .child(div().flex_1())
            .child(
                div()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .text_color(muted)
                    .child(format!("© 2026 {}", self.config.author)),
            )
            .into_any_element()
    }

    pub(crate) fn render_status_bar(&self, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let bg = theme.title_bar;
        let border = theme.title_bar_border;
        let (cpu, used, total) = self.perf;
        let perf_text = if total > 0 {
            format!(
                "CPU {:.0}% · 内存 {} / {}",
                cpu,
                format_size(used),
                format_size(total)
            )
        } else {
            String::new()
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(30.))
            .px_4()
            .flex_shrink_0()
            .bg(bg)
            .border_t_1()
            .border_color(border)
            .text_xs()
            .text_color(muted)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(Icon::new(IconName::Info).with_size(px(12.)).text_color(muted))
                    .child(div().min_w_0().child(self.status_bar_text())),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .flex_shrink_0()
                    .when(!perf_text.is_empty(), |this| {
                        this.child(div().child(perf_text.clone()))
                    })
                    .child(div().child(format!("{} · v1.0.0", self.config.slogan))),
            )
            .into_any_element()
    }

    pub(crate) fn render_page(&self, estimate: &Estimate, cx: &mut Context<Self>) -> AnyElement {
        match self.page {
            Page::Recovery => self.render_recovery(estimate, cx),
            Page::Batch => self.render_batch_page(cx),
            Page::Stats => self.render_stats_page(cx),
            Page::Tools => self.render_tools_page(cx),
            Page::Settings => self.render_settings_page(cx),
            Page::Help => self.render_help_page(cx),
        }
    }
}

impl Render for FileunLockApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.apply_font_scale(window);
        let estimate = self.compute_estimate(cx);
        let bg = cx.theme().background;
        let fg = cx.theme().foreground;
        let maximized = window.is_maximized();

        div()
            .id("root")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(bg)
            .text_color(fg)
            .overflow_hidden()
            .on_drop(cx.listener(
                |this: &mut Self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>| {
                    if this.task.is_some() || this.analyzing {
                        return;
                    }
                    if let Some(path) = paths.paths().first() {
                        this.set_file_path(path.clone(), window, cx);
                    }
                },
            ))
            .on_action(cx.listener(|this: &mut Self, _: &OpenFile, window: &mut Window, cx: &mut Context<Self>| {
                this.set_page(Page::Recovery, cx);
                this.choose_file(window, cx);
            }))
            .on_action(cx.listener(|this: &mut Self, _: &ToggleTheme, _w: &mut Window, cx: &mut Context<Self>| {
                this.toggle_theme(cx);
            }))
            .on_action(cx.listener(|this: &mut Self, _: &StartPause, _w: &mut Window, cx: &mut Context<Self>| {
                this.set_page(Page::Recovery, cx);
                if this.task.is_some() {
                    this.toggle_pause(cx);
                } else {
                    this.start_task(cx);
                }
            }))
            .on_action(cx.listener(|this: &mut Self, _: &StopTask, _w: &mut Window, cx: &mut Context<Self>| {
                this.stop_task(cx);
            }))
            .on_action(cx.listener(|this: &mut Self, _: &ShowRecovery, _w: &mut Window, cx: &mut Context<Self>| {
                this.set_page(Page::Recovery, cx);
            }))
            .on_action(cx.listener(|this: &mut Self, _: &ShowBatch, _w: &mut Window, cx: &mut Context<Self>| {
                this.set_page(Page::Batch, cx);
            }))
            .on_action(cx.listener(|this: &mut Self, _: &ShowStats, _w: &mut Window, cx: &mut Context<Self>| {
                this.set_page(Page::Stats, cx);
            }))
            .on_action(cx.listener(|this: &mut Self, _: &ShowTools, _w: &mut Window, cx: &mut Context<Self>| {
                this.set_page(Page::Tools, cx);
            }))
            .on_action(cx.listener(|this: &mut Self, _: &ShowSettings, _w: &mut Window, cx: &mut Context<Self>| {
                this.set_page(Page::Settings, cx);
            }))
            .on_action(cx.listener(|this: &mut Self, _: &ShowHelp, _w: &mut Window, cx: &mut Context<Self>| {
                this.set_page(Page::Help, cx);
            }))
            .on_scroll_wheel(cx.listener(|this: &mut Self, ev: &ScrollEvent, _w: &mut Window, cx: &mut Context<Self>| { this.zoom_scroll(ev, cx); }))
            .child(self.render_title_bar(maximized, cx))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.render_sidebar(cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .child(self.render_page(&estimate, cx)),
                    ),
            )
            .child(self.render_status_bar(cx))
            .child(self.render_overlays(cx))
    }
}
