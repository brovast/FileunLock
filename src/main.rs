#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod batch;
mod config;
mod engine;
mod pages;
mod stats;
mod tools;
mod tray;
mod voice;

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;

use app::{OpenFile, ShowBatch, ShowHelp, ShowRecovery, ShowSettings, ShowStats, ShowTools, StartPause, StopTask, ToggleTheme};

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            let config = config::AppConfig::load();
            Theme::change(
                if config.dark {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                },
                None,
                cx,
            );
            Theme::update(cx, |theme| {
                theme.font_family = "Microsoft YaHei UI".into();
                theme.mono_font_family = "Consolas".into();
                theme.font_size = px(14.);
            });

            cx.bind_keys([
                KeyBinding::new("ctrl-o", OpenFile, None),
                KeyBinding::new("ctrl-t", ToggleTheme, None),
                KeyBinding::new("ctrl-enter", StartPause, None),
                KeyBinding::new("ctrl-1", ShowRecovery, None),
                KeyBinding::new("ctrl-2", ShowBatch, None),
                KeyBinding::new("ctrl-3", ShowStats, None),
                KeyBinding::new("ctrl-4", ShowTools, None),
                KeyBinding::new("ctrl-5", ShowSettings, None),
                KeyBinding::new("ctrl-6", ShowHelp, None),
            ]);

            let bounds = Bounds::centered(None, size(px(1100.), px(750.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("FileunLock".into()),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                window_min_size: Some(size(px(980.), px(680.))),
                is_resizable: true,
                is_minimizable: true,
                window_background: WindowBackgroundAppearance::Opaque,
                app_id: Some("fileunlock".into()),
                ..Default::default()
            };
            let args: Vec<String> = std::env::args().skip(1).collect();
            let mut initial_path: Option<std::path::PathBuf> = None;
            let mut initial_page: Option<String> = None;
            let mut initial_popup: Option<String> = None;
            let mut i = 0;
            while i < args.len() {
                let a = &args[i];
                if a == "--page" && i + 1 < args.len() {
                    initial_page = Some(args[i + 1].clone());
                    i += 2;
                    continue;
                }
                if let Some(p) = a.strip_prefix("--page=") {
                    initial_page = Some(p.to_string());
                    i += 1;
                    continue;
                }
                if a == "--popup" && i + 1 < args.len() {
                    initial_popup = Some(args[i + 1].clone());
                    i += 2;
                    continue;
                }
                if !a.starts_with('-') && initial_path.is_none() {
                    initial_path = Some(std::path::PathBuf::from(a));
                }
                i += 1;
            }
            gpui_kit::open_window(options, cx, move |window, cx| {
                let initial_path = initial_path.clone();
                let initial_page = initial_page.clone();
                let initial_popup = initial_popup.clone();
                cx.new(|cx| {
                    let mut app = app::FileunLockApp::new(window, cx);
                    if let Some(path) = initial_path {
                        app.set_file_path(path, window, cx);
                    }
                    if let Some(page) = initial_page {
                        app.set_page_by_name(&page, cx);
                    }
                    match initial_popup.as_deref() {
                        Some("guide") => app.open_guide(cx),
                        Some("classic") => app.open_classic(cx),
                        _ => {}
                    }
                    app
                })
            })
            .detach_and_log_err(cx);

            tray::spawn();
        });
}